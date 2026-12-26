#![cfg(any(windows, target_os = "linux"))]

use norisk_capture::audio::decoder::decode_all;
use norisk_capture::audio::encoder::AudioEncoder;
use norisk_capture::fade::Fades;
use norisk_capture::join::joins;
use norisk_capture::pace::Pace;
use norisk_capture::render::render;
use norisk_capture::sound::separate;
use norisk_capture::trim::{AudioFormat, AudioSource};
use norisk_capture::writer::AudioTrack;
use norisk_ipc::{ExportVerticalRequest, Span, SpeedSpan, TrackCut, TrackLevel, Transition, TransitionKind};

const RATE: f64 = 48_000.0;
const TICKS: f64 = 90_000.0;
const ORIGIN: i64 = 45_000;
const SECONDS: f64 = 10.0;

fn voice(stream: u32, seconds: f64) -> f32 {
    let sweep = 0.25 + 0.06 * f64::from(stream);
    let along = seconds.rem_euclid(sweep);
    let phase = 300.0 * along + 8_000.0 * along * along;
    (0.2 * (phase * std::f64::consts::TAU).sin()) as f32
}

fn recorded(stream: u32, label: &str) -> AudioSource {
    let samples: Vec<f32> = (0..(SECONDS * RATE) as usize)
        .flat_map(|index| [voice(stream, index as f64 / RATE); 2])
        .collect();
    let format = norisk_capture::audio::AudioFormat { sample_rate: 48_000, channels: 2 };
    let mut encoder = AudioEncoder::open(format, 192_000).unwrap();
    let mut packets = encoder.push(&samples, ORIGIN * 1_000 / 9).unwrap();
    packets.extend(encoder.finish().unwrap());
    AudioSource {
        format: AudioFormat {
            sample_rate: 48_000,
            channels: 2,
            extradata: encoder.extradata(),
            label: label.into(),
        },
        packets,
        quiet: Vec::new(),
    }
}

fn clip() -> Vec<AudioSource> {
    vec![recorded(0, "Mix"), recorded(1, "Game"), recorded(2, "Microphone")]
}

fn ticks(seconds: f64) -> i64 {
    ORIGIN + (seconds * TICKS).round() as i64
}

fn split(sources: &[AudioSource], request: &ExportVerticalRequest, start: f64, end: f64) -> Vec<AudioTrack> {
    scored(sources, request, start, end, None)
}

fn scored(
    sources: &[AudioSource],
    request: &ExportVerticalRequest,
    start: f64,
    end: f64,
    music: Option<Vec<f32>>,
) -> Vec<AudioTrack> {
    let (start, end) = (ticks(start), ticks(end));
    let pace = Pace::new(request, ORIGIN, start, end);
    let fades = Fades::new(request, pace.squeeze(end) - start);
    let joins = joins(request, &pace, ORIGIN, start, end);
    separate(sources, request, ORIGIN, (start, end), &pace, &fades, &joins, music).unwrap()
}

fn heard(track: &AudioTrack, start: f64) -> Vec<f32> {
    let samples = decode_all(track.sample_rate, track.channels, &track.extradata, &track.packets).unwrap();
    let early = ((ticks(start) - track.packets[0].pts) as f64 / TICKS * RATE).round() as usize;
    samples[early * 2..].chunks_exact(2).map(|frame| frame[0]).collect()
}

fn lag(got: &[f32], at: f64, wanted: impl Fn(f64) -> f32) -> i64 {
    let first = (at * RATE) as i64;
    let score = |shift: i64| -> f64 {
        (0..4_800)
            .map(|step| f64::from(got[(first + shift + step) as usize]) * f64::from(wanted((first + step) as f64 / RATE)))
            .sum()
    };
    (-480..=480).max_by(|a, b| score(*a).total_cmp(&score(*b))).unwrap()
}

fn loudest(got: &[f32], from: f64, to: f64) -> f32 {
    got[(from * RATE) as usize..(to * RATE) as usize].iter().fold(0.0, |peak, sample| peak.max(sample.abs()))
}

fn level(stream: u32, volume: u32) -> TrackLevel {
    TrackLevel { stream, volume, offset_seconds: 0.0, start_seconds: None, end_seconds: None }
}

fn labels(tracks: &[AudioTrack]) -> Vec<&str> {
    tracks.iter().map(|track| track.label.as_str()).collect()
}

#[test]
fn the_mix_comes_first_and_every_source_follows_under_its_own_name() {
    let tracks = split(&clip(), &ExportVerticalRequest::default(), 1.0137, 6.0);
    assert_eq!(labels(&tracks), ["Mix", "Game", "Microphone"]);
    for (stream, track) in tracks.iter().enumerate() {
        let got = heard(track, 1.0137);
        let off = lag(&got, 2.0, |at| voice(stream as u32, at + 1.0137));
        assert!(off.abs() <= 2, "{} is {off} samples off", track.label);
    }
}

#[test]
fn every_track_starts_together_and_runs_equally_long() {
    let request = ExportVerticalRequest {
        levels: vec![
            TrackLevel { start_seconds: Some(3.0), ..level(1, 100) },
            TrackLevel { end_seconds: Some(5.0), ..level(2, 100) },
        ],
        ..Default::default()
    };
    let tracks = split(&clip(), &request, 1.0, 8.0);
    assert_eq!(tracks.len(), 3);
    let times = |track: &AudioTrack| track.packets.iter().map(|packet| packet.pts).collect::<Vec<_>>();
    assert_eq!(times(&tracks[0]), times(&tracks[1]));
    assert_eq!(times(&tracks[0]), times(&tracks[2]));

    let (game, microphone) = (heard(&tracks[1], 1.0), heard(&tracks[2], 1.0));
    assert!(game.len() as f64 / RATE >= 7.0);
    assert!(loudest(&game, 0.1, 1.9) < 0.01 && loudest(&game, 2.1, 6.9) > 0.15);
    assert!(loudest(&microphone, 0.1, 3.9) > 0.15 && loudest(&microphone, 4.1, 6.9) < 0.01);
}

#[test]
fn a_crossfade_reaches_every_separate_track() {
    let request = ExportVerticalRequest {
        removed: vec![Span { start_seconds: 3.0, end_seconds: 5.0 }],
        transitions: vec![Transition { at_seconds: 3.0, kind: TransitionKind::Crossfade, seconds: 1.0 }],
        ..Default::default()
    };
    let tracks = split(&clip(), &request, 1.0, 8.0);
    assert_eq!(labels(&tracks), ["Mix", "Game", "Microphone"]);
    for (stream, track) in tracks.iter().enumerate() {
        let got = heard(track, 1.0);
        let blend = |at: f64| {
            let turn = ((at - 1.5) * std::f64::consts::FRAC_PI_2).clamp(0.0, std::f64::consts::FRAC_PI_2);
            turn.cos() as f32 * voice(stream as u32, at + 1.0) + turn.sin() as f32 * voice(stream as u32, at + 3.0)
        };
        for at in [1.55, 1.75, 1.95, 2.15, 2.35] {
            let off = lag(&got, at, blend);
            let first = (at * RATE) as i64;
            let (mut both, mut alone) = (0.0, 0.0);
            for step in first..first + 4_800 {
                let wanted = f64::from(blend(step as f64 / RATE));
                both += wanted * f64::from(got[(step + off) as usize]);
                alone += wanted * wanted;
            }
            assert!(off.abs() <= 2, "{} is {off} samples off at {at}", track.label);
            assert!((both / alone - 1.0).abs() < 0.1, "{} has {} of its level at {at}", track.label, both / alone);
        }
    }
}

#[test]
fn removed_and_muted_stretches_reach_the_separate_tracks() {
    let removed = [(2.0111, 3.5071), (5.2003, 5.9)];
    let request = ExportVerticalRequest {
        removed: removed.map(|(start_seconds, end_seconds)| Span { start_seconds, end_seconds }).to_vec(),
        muted: vec![TrackCut { stream: 2, start_seconds: 7.0, end_seconds: 8.0 }],
        ..Default::default()
    };
    let tracks = split(&clip(), &request, 1.0, 9.5);
    let gone: f64 = removed.iter().map(|(from, to)| to - from).sum();
    for (stream, track) in tracks.iter().enumerate().skip(1) {
        let got = heard(track, 1.0);
        for (at, before) in [(0.5, 0.0), (1.5, removed[0].1 - removed[0].0), (6.0, gone)] {
            let off = lag(&got, at, |at| voice(stream as u32, at + 1.0 + before));
            assert!(off.abs() <= 2, "{} is {off} samples off at {at}s", track.label);
        }
    }
    let quiet = 7.0 - 1.0 - gone;
    assert!(loudest(&heard(&tracks[1], 1.0), quiet + 0.1, quiet + 0.9) > 0.15);
    assert!(loudest(&heard(&tracks[2], 1.0), quiet + 0.1, quiet + 0.9) < 0.01);
}

#[test]
fn the_separate_tracks_add_up_to_the_mix_at_the_chosen_volumes() {
    let request = ExportVerticalRequest { levels: vec![level(1, 50), level(2, 150)], ..Default::default() };
    let tracks = split(&clip(), &request, 0.0, 5.0);
    let [mix, game, microphone] = [0, 1, 2].map(|index| heard(&tracks[index], 0.0));
    assert!((loudest(&game, 1.0, 4.0) - 0.1).abs() < 0.02);
    assert!((loudest(&microphone, 1.0, 4.0) - 0.3).abs() < 0.03);
    let apart = (48_000..192_000)
        .map(|index| (mix[index] - game[index] - microphone[index]).abs())
        .fold(0f32, f32::max);
    assert!(apart < 0.03, "the tracks miss the mix by {apart}");
}

#[test]
fn a_track_turned_all_the_way_down_is_not_handed_out() {
    let request = ExportVerticalRequest { levels: vec![level(1, 100), level(2, 0)], ..Default::default() };
    assert_eq!(labels(&split(&clip(), &request, 0.0, 5.0)), ["Mix", "Game"]);
    let request = ExportVerticalRequest { levels: vec![level(1, 0), level(2, 0)], ..Default::default() };
    assert!(split(&clip(), &request, 0.0, 5.0).is_empty());
}

#[test]
fn a_nameless_track_is_never_mistaken_for_the_mix() {
    let sources = vec![recorded(0, ""), recorded(1, ""), recorded(2, "Mix")];
    let tracks = split(&sources, &ExportVerticalRequest::default(), 0.0, 5.0);
    assert_eq!(labels(&tracks), ["Mix", "Audio 1", "Audio 2"]);
}

#[test]
#[ignore = "needs a real clip with separate tracks in NRC_TEST_CLIP"]
fn a_saved_file_with_separate_tracks_can_be_edited_again() {
    let source = std::path::PathBuf::from(std::env::var("NRC_TEST_CLIP").unwrap());
    let named = |name: &str| {
        let path = std::env::temp_dir().join(format!("nrc-tracks-{}-{name}.mp4", std::process::id()));
        let _ = std::fs::remove_file(&path);
        path
    };
    let (first, second, small) = (named("first"), named("second"), named("small"));
    let request = ExportVerticalRequest {
        source,
        destination: first.clone(),
        shape: norisk_ipc::ClipShape::Original,
        start_seconds: Some(1.0),
        end_seconds: Some(9.0),
        keep_tracks: true,
        ..Default::default()
    };
    render(&request, |_, _| Ok(())).unwrap();
    let offered = norisk_capture::preview::prepare(&first, true).unwrap();
    let shown: Vec<_> = offered.iter().map(|track| (track.label.as_str(), track.adjustable)).collect();
    assert_eq!(shown, [("Mix", false), ("Game", true), ("Microphone", true)]);

    let again = ExportVerticalRequest {
        source: first.clone(),
        destination: second.clone(),
        start_seconds: Some(0.0),
        end_seconds: Some(6.0),
        removed: vec![Span { start_seconds: 2.0, end_seconds: 3.0 }],
        levels: vec![level(1, 40)],
        ..request.clone()
    };
    render(&again, |_, _| Ok(())).unwrap();
    let written = norisk_capture::trim::read(&second).unwrap();
    let names: Vec<_> = written.audio.iter().map(|track| track.format.label.as_str()).collect();
    assert_eq!(names, ["Mix", "Game", "Microphone"]);
    let counts: Vec<_> = written.audio.iter().map(|track| track.packets.len()).collect();
    assert_eq!(counts, [counts[0]; 3]);

    let limit = 3_000_000;
    let fitted = ExportVerticalRequest { destination: small.clone(), max_bytes: Some(limit), ..request };
    let result = render(&fitted, |_, _| Ok(())).unwrap();
    assert!(result.size_bytes <= limit, "{} bytes", result.size_bytes);
    assert_eq!(norisk_capture::trim::read(&small).unwrap().audio.len(), 3);

    for path in [first, second, small] {
        let _ = std::fs::remove_file(path);
    }
}

#[test]
fn speed_fades_and_music_reach_every_separate_track() {
    let request = ExportVerticalRequest {
        speeds: vec![SpeedSpan { start_seconds: 3.0, end_seconds: 5.0, rate: 2.0 }],
        fade_in_seconds: 0.5,
        fade_out_seconds: 0.5,
        ..Default::default()
    };
    let song: Vec<f32> = (0..(2.0 * RATE) as usize).flat_map(|index| [voice(7, index as f64 / RATE); 2]).collect();
    let tracks = scored(&clip(), &request, 1.0, 9.0, Some(song));
    assert_eq!(labels(&tracks), ["Mix", "Game", "Microphone", "Music"]);

    let times = |track: &AudioTrack| track.packets.iter().map(|packet| packet.pts).collect::<Vec<_>>();
    for track in &tracks {
        assert_eq!(times(track), times(&tracks[0]), "{} runs apart from the mix", track.label);
        let got = heard(track, 1.0);
        assert!((got.len() as f64 / RATE - 7.0).abs() < 0.05, "{} lasts {}", track.label, got.len() as f64 / RATE);
        assert!(loudest(&got, 0.0, 0.02) < 0.03 && loudest(&got, 6.98, 7.0) < 0.03, "{} does not fade", track.label);
    }
    for stream in [1, 2] {
        let got = heard(&tracks[stream as usize], 1.0);
        for (at, skipped) in [(1.0, 0.0), (5.0, 1.0)] {
            let off = lag(&got, at, |at| voice(stream, at + 1.0 + skipped));
            assert!(off.abs() <= 2, "track {stream} is {off} samples off at {at}s");
        }
    }
    let music = heard(&tracks[3], 1.0);
    assert!(lag(&music, 1.0, |at| voice(7, at)).abs() <= 2);
    assert!(loudest(&music, 1.0, 1.9) > 0.15 && loudest(&music, 2.1, 6.9) < 0.01);
}

#[test]
fn music_still_gives_a_mix_when_every_recorded_track_is_off() {
    let request = ExportVerticalRequest { levels: vec![level(1, 0), level(2, 0)], ..Default::default() };
    let tracks = scored(&clip(), &request, 1.0, 4.0, Some(vec![0.2; 48_000 * 2]));
    assert_eq!(labels(&tracks), ["Mix", "Music"]);
}
