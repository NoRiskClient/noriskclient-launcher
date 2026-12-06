#![cfg(any(windows, target_os = "linux"))]

use std::path::{Path, PathBuf};

use anyhow::{bail, Result};
use ffmpeg_next::ffi as ff;
use norisk_capture::buffer::{Packet, RingBuffer};
use norisk_capture::av::av_error;
use norisk_capture::writer::{part_path, staged, sweep_parts, write_mp4, write_mp4_with, TrackInfo};
use norisk_ipc::ClipCodec;


const FPS: i64 = 60;
const STEP: i64 = 90_000 / FPS;
const WIDTH: usize = 320;
const HEIGHT: usize = 240;

#[test]
fn sweeping_removes_only_unfinished_clips() {
    let dir = std::env::temp_dir().join(format!("nrc-sweep-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for name in ["kept.mp4", "cut.mp4.part", "loop.gif.part", "notes.txt.part"] {
        std::fs::write(dir.join(name), b"x").unwrap();
    }

    sweep_parts(&dir);

    let mut left: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    left.sort();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(left, ["kept.mp4", "notes.txt.part"]);
}

fn encode_with_b_frames(frames: usize) -> Option<(Vec<Packet>, Vec<u8>)> {
    unsafe {
        let codec = ff::avcodec_find_encoder_by_name(c"libx264".as_ptr());
        if codec.is_null() {
            return None;
        }
        let context = ff::avcodec_alloc_context3(codec);
        assert!(!context.is_null());
        (*context).width = WIDTH as i32;
        (*context).height = HEIGHT as i32;
        (*context).pix_fmt = ff::AVPixelFormat::AV_PIX_FMT_YUV420P;
        (*context).time_base = ff::AVRational { num: 1, den: 90_000 };
        (*context).framerate = ff::AVRational { num: FPS as i32, den: 1 };
        (*context).gop_size = 30;
        (*context).max_b_frames = 2;
        (*context).flags |= ff::AV_CODEC_FLAG_GLOBAL_HEADER as i32;
        ff::av_opt_set((*context).priv_data, c"preset".as_ptr(), c"ultrafast".as_ptr(), 0);
        let rc = ff::avcodec_open2(context, codec, std::ptr::null_mut());
        assert!(rc >= 0, "libx264 did not open: {}", av_error(rc));

        let frame = ff::av_frame_alloc();
        (*frame).format = ff::AVPixelFormat::AV_PIX_FMT_YUV420P as i32;
        (*frame).width = WIDTH as i32;
        (*frame).height = HEIGHT as i32;
        assert!(ff::av_frame_get_buffer(frame, 0) >= 0);
        let packet = ff::av_packet_alloc();
        let mut out = Vec::new();

        let drain = |out: &mut Vec<Packet>| loop {
            if ff::avcodec_receive_packet(context, packet) < 0 {
                break;
            }
            let bytes = std::slice::from_raw_parts((*packet).data, (*packet).size as usize);
            out.push(Packet {
                data: bytes.into(),
                pts: (*packet).pts,
                dts: (*packet).dts,
                keyframe: (*packet).flags & ff::AV_PKT_FLAG_KEY != 0,
            });
            ff::av_packet_unref(packet);
        };

        for index in 0..frames {
            assert!(ff::av_frame_make_writable(frame) >= 0);
            let luma = (*frame).data[0];
            let stride = (*frame).linesize[0] as usize;
            for row in 0..HEIGHT {
                for col in 0..WIDTH {
                    *luma.add(row * stride + col) = ((row + col + index * 4) & 0xff) as u8;
                }
            }
            for plane in 1..=2 {
                let chroma = (*frame).data[plane];
                let stride = (*frame).linesize[plane] as usize;
                for row in 0..HEIGHT / 2 {
                    std::ptr::write_bytes(chroma.add(row * stride), 128, WIDTH / 2);
                }
            }
            (*frame).pts = index as i64 * STEP;
            assert!(ff::avcodec_send_frame(context, frame) >= 0);
            drain(&mut out);
        }
        ff::avcodec_send_frame(context, std::ptr::null());
        drain(&mut out);

        let extradata = std::slice::from_raw_parts(
            (*context).extradata,
            (*context).extradata_size as usize,
        )
        .to_vec();

        let mut packet = packet;
        ff::av_packet_free(&mut packet);
        let mut frame = frame;
        ff::av_frame_free(&mut frame);
        let mut context = context;
        ff::avcodec_free_context(&mut context);

        Some((out, extradata))
    }
}

#[test]
fn b_frame_packets_survive_the_ring_and_the_muxer_in_decode_order() {
    let Some((packets, extradata)) = encode_with_b_frames(90) else {
        eprintln!("libx264 is not in this FFmpeg build; skipping");
        return;
    };
    assert!(
        packets.iter().any(|p| p.pts != p.dts),
        "the encoder produced no reordering, the test proves nothing"
    );

    let mut ring = RingBuffer::new(30.0, 90_000);
    for packet in &packets {
        ring.push(packet.clone());
    }
    let clip = ring
        .extract_around(ring.newest_pts(), 100.0, 0.0)
        .expect("the ring holds the whole encode");
    assert_eq!(clip.packets.len(), packets.len());

    let path = std::env::temp_dir().join(format!("nrc-bframes-{}.mp4", std::process::id()));
    let track = TrackInfo {
        width: WIDTH as u32,
        height: HEIGHT as u32,
        fps: FPS as u32,
        time_base_den: 90_000,
        codec: ClipCodec::H264,
        extradata,
    };
    let written = write_mp4(&clip, &path, &track, &[]).expect("muxing failed");
    assert_eq!(written.path, path);
    assert_eq!(written.size_bytes, std::fs::metadata(&path).unwrap().len());
    assert!(!part_path(&path).exists(), "nothing half-written may stay behind");
    let back = norisk_capture::trim::read(&path).expect("demuxing failed");
    let _ = std::fs::remove_file(&path);

    assert_eq!(back.video.len(), packets.len());
    assert!(
        back.video.windows(2).all(|pair| pair[0].dts < pair[1].dts),
        "dts must climb in decode order"
    );
    let mut shown: Vec<i64> = back.video.iter().map(|p| p.pts - back.first_pts).collect();
    shown.sort_unstable();
    let expected: Vec<i64> = (0..90).map(|i| i * STEP).collect();
    assert_eq!(shown, expected, "every frame must come back at its display time");
    assert!(
        (written.duration_seconds - 1.5).abs() < 0.1,
        "90 frames at 60 fps should be 1.5s, got {:.2}s",
        written.duration_seconds
    );
}

fn top_level_boxes(path: &Path) -> Vec<String> {
    let bytes = std::fs::read(path).unwrap();
    let mut names = Vec::new();
    let mut at = 0usize;
    while at + 8 <= bytes.len() {
        let size = u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
        names.push(String::from_utf8_lossy(&bytes[at + 4..at + 8]).into_owned());
        if size < 8 {
            break;
        }
        at += size;
    }
    names
}

#[test]
fn faststart_puts_the_index_before_the_frames() {
    let Some((packets, extradata)) = encode_with_b_frames(30) else {
        eprintln!("libx264 is not in this FFmpeg build; skipping");
        return;
    };
    let mut ring = RingBuffer::new(30.0, 90_000);
    for packet in &packets {
        ring.push(packet.clone());
    }
    let clip = ring.extract_around(ring.newest_pts(), 100.0, 0.0).unwrap();
    let track = TrackInfo {
        width: WIDTH as u32,
        height: HEIGHT as u32,
        fps: FPS as u32,
        time_base_den: 90_000,
        codec: ClipCodec::H264,
        extradata,
    };

    let dir = scratch("faststart");
    let index_of = |boxes: &[String], name: &str| boxes.iter().position(|b| b == name).unwrap();
    for (faststart, moov_first) in [(true, true), (false, false)] {
        let path = dir.join(format!("{faststart}.mp4"));
        write_mp4_with(&clip, &path, &track, &[], faststart).expect("muxing failed");
        let boxes = top_level_boxes(&path);
        assert_eq!(
            index_of(&boxes, "moov") < index_of(&boxes, "mdat"),
            moov_first,
            "faststart {faststart}: {boxes:?}"
        );
        assert_eq!(norisk_capture::trim::read(&path).expect("demuxing failed").video.len(), packets.len());
    }
    assert_eq!(names_in(&dir).len(), 2, "nothing half-written may stay behind");
    let _ = std::fs::remove_dir_all(&dir);
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("nrc-staged-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    dir
}

fn names_in(dir: &Path) -> Vec<String> {
    std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect()
}

#[test]
fn a_write_that_fails_halfway_leaves_nothing_in_the_folder() {
    let dir = scratch("fails");
    let destination = dir.join("fight.mp4");

    let result = staged(&destination, |part| -> Result<()> {
        std::fs::write(part, b"half a clip")?;
        bail!("the drive filled up")
    });

    assert!(result.is_err());
    assert_eq!(names_in(&dir), Vec::<String>::new());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_write_that_fails_keeps_the_file_it_would_have_replaced() {
    let dir = scratch("keeps");
    let destination = dir.join("fight.mp4");
    std::fs::write(&destination, b"the old clip").unwrap();

    let result = staged(&destination, |part| -> Result<()> {
        std::fs::write(part, b"half a clip")?;
        bail!("the encoder gave up")
    });

    assert!(result.is_err());
    assert_eq!(names_in(&dir), vec!["fight.mp4".to_string()]);
    assert_eq!(std::fs::read(&destination).unwrap(), b"the old clip");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_write_in_progress_never_looks_like_a_clip_and_a_finished_one_does() {
    let dir = scratch("finishes");
    let destination = dir.join("fight.mp4");

    staged(&destination, |part| -> Result<()> {
        assert_eq!(part.parent(), destination.parent());
        assert_ne!(
            part.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase),
            Some("mp4".to_string())
        );
        assert!(!destination.exists());
        std::fs::write(part, b"a whole clip")?;
        Ok(())
    })
    .unwrap();

    assert_eq!(names_in(&dir), vec!["fight.mp4".to_string()]);
    assert_eq!(std::fs::read(&destination).unwrap(), b"a whole clip");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
#[ignore = "needs a real clip in NRC_TEST_CLIP"]
fn a_written_clip_says_which_colours_it_holds() {
    let source = std::path::PathBuf::from(std::env::var("NRC_TEST_CLIP").unwrap());
    let destination = std::env::temp_dir().join("nrc-colour-test.mp4");
    let _ = std::fs::remove_file(&destination);

    norisk_capture::trim::trim(&source, &destination, 0.0, 2.0, None, None, &[]).unwrap();

    let probe = std::process::Command::new("ffprobe")
        .args([
            "-hide_banner", "-v", "error", "-select_streams", "v:0",
            "-show_entries",
            "stream=color_space,color_primaries,color_transfer,color_range",
            "-of", "default=noprint_wrappers=1",
        ])
        .arg(&destination)
        .output()
        .expect("ffprobe");
    let text = String::from_utf8_lossy(&probe.stdout).to_string();
    eprintln!("{text}");

    for wanted in [
        "color_space=bt709",
        "color_primaries=bt709",
        "color_transfer=bt709",
        "color_range=tv",
    ] {
        assert!(text.contains(wanted), "missing {wanted} in:\n{text}");
    }
}
