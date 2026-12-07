#![cfg(target_os = "linux")]

use std::time::Instant;

use norisk_capture::audio::{Track, GAME_LABEL, MIC_LABEL, MIX_LABEL};
use norisk_capture::linux::app_audio::Apps;
use norisk_capture::linux::audio::{AudioCapture, AudioPlan, Feed, Source};
use norisk_ipc::{AudioSourceChoice, CaptureConfig};

fn plan(microphone: bool) -> AudioPlan {
    let mut sources = vec![Source { track: Track::Game, feed: Feed::Output(None), gain: 1.0 }];
    if microphone {
        sources.push(Source { track: Track::Microphone, feed: Feed::Microphone(None), gain: 1.0 });
    }
    AudioPlan { sources, denoise: microphone, mono: microphone }
}

fn config(choice: AudioSourceChoice) -> CaptureConfig {
    CaptureConfig {
        capture_audio: true,
        audio_source: choice,
        game_volume: 80,
        other_volume: 50,
        ..CaptureConfig::default()
    }
}

#[test]
fn plans_follow_the_chosen_audio_source() {
    let feeds = |config: &CaptureConfig, pid| {
        AudioPlan::from_config(config, pid)
            .map(|plan| plan.sources.into_iter().map(|s| (s.track, s.feed, s.gain)).collect::<Vec<_>>())
    };
    assert_eq!(
        feeds(&config(AudioSourceChoice::GameOnly), Some(7)),
        Some(vec![(Track::Game, Feed::Programs(Apps::Only(7)), 0.8)])
    );
    assert_eq!(
        feeds(&config(AudioSourceChoice::Both), Some(7)),
        Some(vec![
            (Track::Game, Feed::Programs(Apps::Only(7)), 0.8),
            (Track::Other, Feed::Programs(Apps::AllBut(7)), 0.5),
        ])
    );
    assert_eq!(
        feeds(&config(AudioSourceChoice::GameOnly), None),
        Some(vec![(Track::Game, Feed::Output(None), 0.5)])
    );
    let mut excluding = config(AudioSourceChoice::System);
    excluding.excluded_audio_executable = Some(" Discord ".into());
    assert_eq!(
        feeds(&excluding, Some(7)),
        Some(vec![(Track::Game, Feed::Programs(Apps::AllButExecutable("Discord".into())), 0.5)])
    );
    excluding.audio_device_id = Some("hdmi".into());
    assert_eq!(feeds(&excluding, Some(7)), Some(vec![(Track::Game, Feed::Output(Some("hdmi".into())), 0.5)]));
    let mut silent = config(AudioSourceChoice::Both);
    silent.capture_audio = false;
    assert_eq!(feeds(&silent, Some(7)), None);
}

#[test]
#[ignore = "needs a running sound server"]
fn records_game_and_other_programs_apart() {
    let plan = AudioPlan {
        sources: vec![
            Source { track: Track::Game, feed: Feed::Programs(Apps::Only(std::process::id())), gain: 1.0 },
            Source { track: Track::Other, feed: Feed::Programs(Apps::AllBut(std::process::id())), gain: 1.0 },
            Source { track: Track::Microphone, feed: Feed::Microphone(None), gain: 1.0 },
        ],
        denoise: false,
        mono: false,
    };
    let audio = AudioCapture::start(Instant::now(), 10.0, &plan).expect("audio threads");
    std::thread::sleep(std::time::Duration::from_secs(3));
    audio.tap.settle();
    let labels: Vec<_> = audio.tap.stems.iter().map(|stem| stem.label).collect();
    assert_eq!(labels, [MIX_LABEL, GAME_LABEL, MIC_LABEL]);
    for stem in &audio.tap.stems {
        let seconds = stem.ring.lock().unwrap().duration_seconds();
        assert!(seconds > 2.0, "the {} track holds only {seconds:.2}s", stem.label);
    }
}

#[test]
#[ignore = "needs a running sound server"]
fn records_the_default_monitor() {
    let audio = AudioCapture::start(Instant::now(), 10.0, &plan(false)).expect("audio threads");
    std::thread::sleep(std::time::Duration::from_secs(2));
    assert_eq!(audio.tap.stems.len(), 1);
    let ring = audio.tap.stems[0].ring.lock().unwrap();
    assert!(ring.duration_seconds() > 1.5, "only {:.2}s of audio", ring.duration_seconds());
}

#[test]
#[ignore = "needs a running sound server and a microphone"]
fn records_system_audio_and_the_microphone_as_three_tracks() {
    let audio = AudioCapture::start(Instant::now(), 10.0, &plan(true)).expect("audio threads");
    std::thread::sleep(std::time::Duration::from_secs(3));
    audio.tap.settle();
    let labels: Vec<_> = audio.tap.stems.iter().map(|stem| stem.label).collect();
    assert_eq!(labels, [MIX_LABEL, GAME_LABEL, MIC_LABEL]);
    for stem in &audio.tap.stems {
        let seconds = stem.ring.lock().unwrap().duration_seconds();
        assert!(seconds > 2.0, "the {} track holds only {seconds:.2}s", stem.label);
    }
}
