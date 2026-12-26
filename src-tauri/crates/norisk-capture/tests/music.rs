#![cfg(any(windows, target_os = "linux"))]

use std::path::{Path, PathBuf};

use norisk_capture::audio::decoder::decode_all;
use norisk_capture::audio::file::decode_stretch;
use norisk_capture::music::{bed, fade_out, limit, under, MediaFault, CEILING};
use norisk_capture::render::render;
use norisk_capture::trim::{decoded_audio, read};
use norisk_ipc::{ClipShape, ExportVerticalRequest, MusicTrack, Span, SpeedSpan, TrackLevel};

const RATE: usize = 48_000;
const SONG_SECONDS: usize = 20;

fn pitch_at(second: usize) -> f64 {
    500.0 + 100.0 * second as f64
}

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("nrc-music-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.join(name)
}

fn wav(name: &str, rate: usize, seconds: usize, loud: f64) -> PathBuf {
    let mut data = Vec::new();
    for frame in 0..rate * seconds {
        let at = frame as f64 / rate as f64;
        let value = (std::f64::consts::TAU * pitch_at(frame / rate) * at).sin() * loud;
        let sample = (value * f64::from(i16::MAX)) as i16;
        data.extend_from_slice(&sample.to_le_bytes());
        data.extend_from_slice(&sample.to_le_bytes());
    }
    let mut file = Vec::new();
    file.extend_from_slice(b"RIFF");
    file.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    file.extend_from_slice(b"WAVEfmt ");
    file.extend_from_slice(&16u32.to_le_bytes());
    file.extend_from_slice(&1u16.to_le_bytes());
    file.extend_from_slice(&2u16.to_le_bytes());
    file.extend_from_slice(&(rate as u32).to_le_bytes());
    file.extend_from_slice(&(rate as u32 * 4).to_le_bytes());
    file.extend_from_slice(&4u16.to_le_bytes());
    file.extend_from_slice(&16u16.to_le_bytes());
    file.extend_from_slice(b"data");
    file.extend_from_slice(&(data.len() as u32).to_le_bytes());
    file.extend_from_slice(&data);
    let path = temp(name);
    std::fs::write(&path, file).unwrap();
    path
}

fn song(path: PathBuf, from_seconds: f64) -> MusicTrack {
    MusicTrack { path, from_seconds, volume: 100, fade_seconds: 0.0 }
}

fn strength(samples: &[f32], at: f64, pitch: f64) -> f64 {
    let first = (at * RATE as f64) as usize;
    let (mut real, mut imaginary) = (0.0, 0.0);
    let count = RATE / 10;
    for index in 0..count {
        let Some(sample) = samples.get((first + index) * 2) else { break };
        let turn = std::f64::consts::TAU * pitch * index as f64 / RATE as f64;
        real += f64::from(*sample) * turn.cos();
        imaginary += f64::from(*sample) * turn.sin();
    }
    2.0 * real.hypot(imaginary) / count as f64
}

fn loudest(samples: &[f32]) -> f32 {
    samples.iter().fold(0.0, |peak, sample| peak.max(sample.abs()))
}

fn sound_of(path: &Path) -> Vec<f32> {
    let clip = read(path).unwrap();
    assert_eq!(clip.audio.len(), 1, "a saved clip has one track");
    let track = &clip.audio[0];
    decode_all(track.format.sample_rate, track.format.channels, &track.format.extradata, &track.packets).unwrap()
}

#[test]
fn a_song_starts_at_the_chosen_second_whatever_its_sample_rate() {
    for rate in [44_100, 48_000] {
        let path = wav(&format!("from-{rate}.wav"), rate, SONG_SECONDS, 0.5);
        let samples = decode_stretch(&path, 7.0, 3.0).unwrap();
        assert_eq!(samples.len(), 3 * RATE * 2);
        for second in 0..3 {
            let at = second as f64 + 0.4;
            assert!(strength(&samples, at, pitch_at(7 + second)) > 0.45, "{rate} Hz, second {second}");
            assert!(strength(&samples, at, pitch_at(8 + second)) < 0.05);
        }
    }
}

#[test]
fn a_song_that_ends_early_simply_ends() {
    let path = wav("early.wav", 48_000, 4, 0.5);
    assert_eq!(decode_stretch(&path, 3.0, 10.0).unwrap().len(), RATE * 2);
    assert!(decode_stretch(&path, 9.0, 10.0).unwrap().is_empty());
}

#[test]
fn a_file_that_is_no_song_or_gone_is_named_as_such() {
    let fake = temp("playlist.mp3");
    std::fs::write(&fake, "#EXTM3U\n#EXT-X-TARGETDURATION:1\n#EXTINF:1,\n/etc/hostname\n").unwrap();
    for path in [fake, temp("nowhere.mp3")] {
        let error = bed(&song(path, 0.0), 2.0).unwrap_err();
        assert!(error.is::<MediaFault>(), "{error:#}");
    }
}

#[test]
fn the_fade_ends_in_silence_and_leaves_the_rest_alone() {
    let mut samples = vec![1.0f32; 1000 * 2];
    fade_out(&mut samples, 100);
    assert!(samples[..900 * 2].iter().all(|sample| *sample == 1.0));
    assert!((samples[950 * 2] - 0.5).abs() < 0.02);
    assert_eq!(samples[999 * 2 + 1], 0.0);

    let mut short = vec![1.0f32; 10 * 2];
    fade_out(&mut short, 100);
    assert_eq!(short[19], 0.0);
    fade_out(&mut [], 100);
}

#[test]
fn a_limited_mix_never_clips_and_quiet_parts_keep_their_level() {
    let mut samples: Vec<f32> = (0..RATE * 4)
        .map(|index| if (RATE * 2..RATE * 2 + 9_000).contains(&index) { 1.9 } else { 0.4 })
        .map(|level: f32| level)
        .enumerate()
        .map(|(index, level)| if index / 2 % 2 == 0 { level } else { -level })
        .collect();
    limit(&mut samples);
    assert!(loudest(&samples) <= CEILING);
    assert!((samples[RATE / 2].abs() - 0.4).abs() < 1e-6);
    assert!((samples[RATE * 4 - 2].abs() - 0.4).abs() < 1e-6);
    let step = samples.chunks(2).map(|pair| pair[0].abs()).collect::<Vec<_>>();
    assert!(step[..RATE - 1_000].windows(2).all(|pair| (pair[0] - pair[1]).abs() < 0.001), "the gain jumped");

    let mut quiet = vec![0.5f32; 5_000];
    limit(&mut quiet);
    assert!(quiet.iter().all(|sample| *sample == 0.5));
}

#[test]
fn a_clip_without_sound_gets_only_the_song() {
    let path = wav("alone.wav", 48_000, SONG_SECONDS, 0.5);
    let tracks = under(&[], &[], bed(&song(path, 2.0), 3.0).unwrap(), 0).unwrap();
    assert_eq!(tracks.len(), 1);
    let track = &tracks[0];
    let samples = decode_all(track.sample_rate, track.channels, &track.extradata, &track.packets).unwrap();
    assert!(strength(&samples, 1.5, pitch_at(3)) > 0.4);
    assert!(under(&[], &[], Vec::new(), 0).unwrap().is_empty());
}

fn clip() -> PathBuf {
    std::env::var("NRC_TEST_CLIP").unwrap().into()
}

fn request(name: &str, music: MusicTrack) -> ExportVerticalRequest {
    ExportVerticalRequest {
        source: clip(),
        destination: temp(name),
        shape: ClipShape::Original,
        start_seconds: Some(1.0),
        end_seconds: Some(12.0),
        music: Some(music),
        ..Default::default()
    }
}

fn silent_levels() -> Vec<TrackLevel> {
    (1..=2)
        .map(|stream| TrackLevel {
            stream,
            volume: 0,
            offset_seconds: 0.0,
            start_seconds: None,
            end_seconds: None,
        })
        .collect()
}

#[test]
#[ignore = "needs a real clip in NRC_TEST_CLIP"]
fn the_song_plays_on_through_a_cut_and_stops_with_the_clip() {
    let mut request = request("cut.mp4", song(wav("cut.wav", 44_100, SONG_SECONDS, 0.6), 3.0));
    request.levels = silent_levels();
    request.removed = vec![Span { start_seconds: 4.0, end_seconds: 9.0 }];
    let made = render(&request, |_, _| Ok(())).unwrap();
    assert!((made.duration_seconds - 6.0).abs() < 0.1, "{}", made.duration_seconds);

    let samples = sound_of(&made.path);
    for second in 0..6 {
        let at = second as f64 + 0.5;
        let right = strength(&samples, at, pitch_at(3 + second));
        assert!(right > 0.5, "second {second}: {right}");
    }
    let seconds = samples.len() as f64 / 2.0 / RATE as f64;
    assert!((5.95..6.1).contains(&seconds), "{seconds}");
}

#[test]
#[ignore = "needs a real clip in NRC_TEST_CLIP"]
fn a_loud_song_joins_the_sound_of_the_clip_without_clipping() {
    let path = wav("loud.wav", 48_000, SONG_SECONDS, 0.99);
    let mut request = request("loud.mp4", song(path, 0.0));
    let made = render(&request, |_, _| Ok(())).unwrap();
    let mixed = sound_of(&made.path);
    let clipped = mixed.iter().filter(|sample| sample.abs() > 1.0).count();
    assert!(clipped * 10_000 < mixed.len(), "{clipped} of {} samples clip", mixed.len());
    assert!(strength(&mixed, 2.5, pitch_at(2)) > 0.3);

    let source = read(&clip()).unwrap();
    let (_, original) = decoded_audio(&source.audio, &[]).unwrap().unwrap();
    let tones: Vec<f64> = (1..=40)
        .map(|step| step as f64 * 55.0)
        .filter(|pitch| strength(&original, 3.5, *pitch) > 0.05)
        .collect();
    assert!(!tones.is_empty(), "the sample has no tone to look for");
    for pitch in tones {
        assert!(strength(&mixed, 2.5, pitch) > 0.02, "{pitch} Hz is gone");
    }

    request.music = None;
    request.destination = temp("without.mp4");
    let plain = sound_of(&render(&request, |_, _| Ok(())).unwrap().path);
    assert!(strength(&plain, 2.5, pitch_at(2)) < 0.05);
}

#[test]
#[ignore = "needs a real clip in NRC_TEST_CLIP"]
fn a_size_limit_still_holds_with_a_song() {
    let mut request = request("sized.mp4", song(wav("sized.wav", 48_000, SONG_SECONDS, 0.5), 0.0));
    request.max_bytes = Some(6_000_000);
    let made = render(&request, |_, _| Ok(())).unwrap();
    assert!(made.size_bytes <= 6_000_000, "{}", made.size_bytes);
    assert!(strength(&sound_of(&made.path), 4.5, pitch_at(4)) > 0.4);
}

#[test]
#[ignore = "needs a real clip in NRC_TEST_CLIP"]
fn a_gif_does_not_even_look_for_the_song() {
    let edit = request("unused.mp4", song(temp("gone.mp3"), 0.0));
    let gif = norisk_capture::gif::to_edited_gif(edit, &temp("song.gif"), |_, _| Ok(())).unwrap();
    assert!(gif.frames > 10);
}

#[test]
#[ignore = "needs a real clip in NRC_TEST_CLIP"]
fn the_song_keeps_its_own_pace_under_slow_motion_and_fades_with_the_clip() {
    let mut request = request("slow.mp4", song(wav("slow.wav", 48_000, SONG_SECONDS, 0.6), 0.0));
    request.levels = silent_levels();
    let plain = render(&request, |_, _| Ok(())).unwrap().duration_seconds;

    request.speeds = vec![SpeedSpan { start_seconds: 3.0, end_seconds: 5.0, rate: 0.5 }];
    request.removed = vec![Span { start_seconds: 6.0, end_seconds: 8.0 }];
    request.fade_in_seconds = 2.0;
    request.fade_out_seconds = 2.0;
    request.destination = temp("slowed.mp4");
    let made = render(&request, |_, _| Ok(())).unwrap();
    assert!((made.duration_seconds - plain).abs() < 0.1, "{} {plain}", made.duration_seconds);

    let samples = sound_of(&made.path);
    let last = made.duration_seconds.round() as usize - 1;
    for second in 2..last - 1 {
        let right = strength(&samples, second as f64 + 0.5, pitch_at(second));
        assert!(right > 0.5, "second {second}: {right}");
    }
    let opening = strength(&samples, 0.5, pitch_at(0));
    let closing = strength(&samples, last as f64 + 0.5, pitch_at(last));
    assert!(opening < 0.3 && closing < 0.3, "{opening} {closing}");
}
