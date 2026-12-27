#![cfg(any(windows, target_os = "linux"))]

use std::path::PathBuf;

use norisk_capture::music::MediaFault;
use norisk_capture::overlay::{to_yuv, Channel, Plane, Rect, Stamps};
use norisk_capture::render::render;
use norisk_capture::sticker::{contain, load, Picture};
use norisk_ipc::{ClipOverlay, ClipShape, ExportVerticalRequest, Motion, OverlayKind, Span};

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("nrc-sticker-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.join(name)
}

fn png(name: &str, size: (u32, u32), pixel: impl Fn(u32, u32) -> [u8; 4]) -> PathBuf {
    let path = temp(name);
    let mut encoder = png::Encoder::new(std::fs::File::create(&path).unwrap(), size.0, size.1);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let data: Vec<u8> = (0..size.1).flat_map(|y| (0..size.0).map(move |x| (x, y))).flat_map(|(x, y)| pixel(x, y)).collect();
    encoder.write_header().unwrap().write_image_data(&data).unwrap();
    path
}

fn overlay(image: PathBuf) -> ClipOverlay {
    ClipOverlay {
        kind: OverlayKind::Sticker { image, motion: None },
        left: 0.25,
        top: 0.25,
        width: 0.5,
        height: 0.5,
        start_seconds: 1.0,
        end_seconds: 2.0,
    }
}

#[test]
fn a_picture_keeps_its_shape_in_the_middle_of_its_box() {
    assert_eq!(contain((100, 50), (200, 200)), (0, 50, 200, 100));
    assert_eq!(contain((50, 100), (200, 200)), (50, 0, 100, 200));
    assert_eq!(contain((512, 512), (30, 30)), (0, 0, 30, 30));
    assert_eq!(contain((1000, 1), (10, 10)), (0, 4, 10, 1));
    assert_eq!(contain((0, 5), (10, 10)), (0, 0, 0, 0));
}

#[test]
fn invisible_pixels_never_tint_the_edge() {
    let rgba: Vec<u8> = (0..64 * 64)
        .flat_map(|at| if at % 64 < 32 { [0, 0, 0, 255] } else { [255, 255, 255, 0] })
        .collect();
    let picture = Picture::new((64, 64), &rgba);
    let (alpha, luma) = picture.pressed(21, 21, Channel::Luma);
    let edge: Vec<usize> = (0..alpha.len()).filter(|&at| alpha[at] > 0).collect();
    assert!(edge.iter().any(|&at| alpha[at] < 255), "there is no soft edge to look at");
    for at in edge {
        assert!(luma[at] <= 18, "black turned grey: {}", luma[at]);
    }
}

#[test]
fn a_half_see_through_sticker_mixes_with_the_picture() {
    let path = png("half.png", (8, 8), |x, _| [255, 255, 255, if x < 4 { 128 } else { 0 }]);
    let one = overlay(path);
    let mut stamps = Stamps::with_pictures(std::slice::from_ref(&one)).unwrap();
    let mut data = vec![16u8; 16 * 16];
    let mut plane = Plane { data: &mut data, stride: 16, width: 16, height: 16, channel: Channel::Luma };
    stamps.apply(0, &mut plane, Rect { left: 4, top: 4, width: 8, height: 8 }, &one.kind);
    assert!((i32::from(data[5 * 16 + 5]) - 126).abs() <= 2, "{}", data[5 * 16 + 5]);
    assert_eq!(data[5 * 16 + 11], 16, "the empty half was painted");
    assert_eq!(data[0], 16);
}

#[test]
fn a_missing_or_broken_picture_is_an_error() {
    let broken = temp("broken.png");
    std::fs::write(&broken, b"\x89PNG\r\n\x1a\nnothing").unwrap();
    for path in [temp("nowhere.png"), broken] {
        assert!(load(&path, None).is_err());
        assert!(Stamps::with_pictures(&[overlay(path)]).is_err());
    }
}

fn request(name: &str, image: PathBuf) -> ExportVerticalRequest {
    ExportVerticalRequest {
        source: std::env::var("NRC_TEST_CLIP").unwrap().into(),
        destination: temp(name),
        shape: ClipShape::Original,
        end_seconds: Some(4.0),
        overlays: vec![overlay(image)],
        ..Default::default()
    }
}

#[test]
#[ignore = "needs a real clip in NRC_TEST_CLIP"]
fn a_sticker_is_rendered_and_a_missing_one_named() {
    let art = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../stickers/crown.png");
    let made = render(&request("crown.mp4", art), |_, _| Ok(())).unwrap();
    assert!((made.duration_seconds - 4.0).abs() < 0.1);

    let error = render(&request("gone.mp4", temp("nowhere.png")), |_, _| Ok(())).unwrap_err();
    assert!(error.is::<MediaFault>(), "{error:#}");
}

const COLOURS: [[u8; 4]; 3] = [[255, 0, 0, 255], [0, 255, 0, 255], [0, 0, 255, 255]];

fn moving(name: &str) -> ClipOverlay {
    let sheet = png(name, (128, 128), |x, y| COLOURS.get((y / 64 * 2 + x / 64) as usize).copied().unwrap_or([0; 4]));
    let motion = Motion { columns: 2, width: 64, height: 64, delays: vec![200, 100, 200] };
    ClipOverlay { kind: OverlayKind::Sticker { image: sheet, motion: Some(motion) }, ..overlay(PathBuf::new()) }
}

#[test]
fn a_moving_sticker_shows_only_the_picture_of_the_moment() {
    let one = moving("moving.png");
    let mut stamps = Stamps::with_pictures(std::slice::from_ref(&one)).unwrap();
    let rect = Rect { left: 0, top: 0, width: 40, height: 40 };
    let mut shown = |seconds: f64| {
        let mut data = vec![200u8; 40 * 40];
        let mut plane = Plane { data: &mut data, stride: 40, width: 40, height: 40, channel: Channel::Luma };
        stamps.turn(0, &one.kind, seconds);
        stamps.apply(0, &mut plane, rect, &one.kind);
        assert!(data.iter().all(|value| *value == data[0]), "a neighbour shines through");
        data[0]
    };
    let luma = |at: usize| to_yuv(u32::from_be_bytes([0, COLOURS[at][0], COLOURS[at][1], COLOURS[at][2]])).0;
    for (seconds, frame) in [(0.0, 0), (0.199, 0), (0.2, 1), (0.3, 2), (0.5, 0), (0.71, 1), (0.0, 0)] {
        assert_eq!(shown(seconds), luma(frame), "{seconds}");
    }
}

#[test]
fn a_moving_sticker_that_does_not_match_its_sheet_is_an_error() {
    let mut one = moving("mismatch.png");
    let OverlayKind::Sticker { motion: Some(motion), .. } = &mut one.kind else { unreachable!() };
    motion.width = 65;
    assert!(Stamps::with_pictures(&[one]).is_err());
}

fn dominant(clip: &std::path::Path) -> Vec<char> {
    let shown = std::process::Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(clip)
        .args(["-fps_mode", "passthrough", "-vf", "crop=2:2,format=rgb24", "-f", "rawvideo", "-"])
        .output()
        .expect("ffmpeg is needed to look at the result");
    shown
        .stdout
        .chunks_exact(12)
        .map(|pixels| match pixels[..3] {
            [200..=255, 0..60, 0..60] => 'r',
            [0..60, 200..=255, 0..60] => 'g',
            [0..60, 0..60, 200..=255] => 'b',
            _ => '-',
        })
        .collect()
}

#[test]
#[ignore = "needs a real clip in NRC_TEST_CLIP"]
fn a_moving_sticker_follows_the_finished_clip() {
    let mut one = moving("follow.png");
    (one.start_seconds, one.end_seconds) = (0.5, 3.5);
    let made = |name: &str, removed: Vec<Span>, start: Option<f64>| {
        let request = ExportVerticalRequest {
            overlays: vec![one.clone()],
            removed,
            start_seconds: start,
            ..request(name, PathBuf::new())
        };
        render(&request, |_, _| Ok(())).unwrap();
        dominant(&temp(name))
    };
    let runs = |frames: &[char]| {
        let mut out: Vec<(char, usize)> = Vec::new();
        for frame in frames.iter().skip_while(|frame| **frame == '-').take_while(|frame| **frame != '-') {
            match out.last_mut() {
                Some((last, count)) if last == frame => *count += 1,
                _ => out.push((*frame, 1)),
            }
        }
        out
    };
    let check = |frames: &[char], what: &str| {
        let runs = runs(frames);
        assert!(runs.len() > 6, "{what}: {runs:?}");
        for (at, (colour, count)) in runs[..runs.len() - 1].iter().enumerate() {
            assert_eq!(*colour, ['r', 'g', 'b'][at % 3], "{what}: {runs:?}");
            let expected = [12, 6, 12][at % 3];
            assert!(count.abs_diff(expected) <= 1, "{what}: {runs:?}");
        }
    };
    check(&made("follow.mp4", vec![], None), "plain");
    let gap = Span { start_seconds: 1.13, end_seconds: 2.21 };
    check(&made("follow-cut.mp4", vec![gap], None), "with a removed part");
    check(&made("follow-late.mp4", vec![], Some(0.87)), "starting inside the sticker");
}

#[test]
#[ignore = "needs a real clip in NRC_TEST_CLIP"]
fn a_moving_sticker_also_moves_in_an_exported_gif() {
    let mut one = moving("in-gif.png");
    (one.start_seconds, one.end_seconds) = (0.0, 4.0);
    let edit = ExportVerticalRequest { overlays: vec![one], ..request("unused.mp4", PathBuf::new()) };
    norisk_capture::gif::to_edited_gif(edit, &temp("moving.gif"), |_, _| Ok(())).unwrap();
    let shown = dominant(&temp("moving.gif"));
    for colour in ['r', 'g', 'b'] {
        assert!(shown.iter().filter(|frame| **frame == colour).count() >= 6, "{colour}: {shown:?}");
    }
}
