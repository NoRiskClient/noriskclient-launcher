#![cfg(windows)]

use norisk_capture::engine::{needs_restart, outgrows};
use norisk_ipc::{CaptureConfig, EncoderPreference};

#[test]
fn only_a_window_that_outgrows_the_recording_rebuilds_it() {
    assert!(!outgrows((854, 480), (1280, 672)));
    assert!(!outgrows((1280, 672), (1280, 672)));
    assert!(outgrows((1280, 672), (854, 480)));
    assert!(outgrows((1280, 720), (1280, 672)));
    assert!(outgrows((960, 720), (1280, 672)));
}

fn base() -> CaptureConfig {
    CaptureConfig::default()
}

#[test]
fn resolution_and_encoder_changes_force_a_restart() {
    let mut next = base();
    next.width = 1280;
    assert!(needs_restart(&base(), &next));

    let mut next = base();
    next.encoder = EncoderPreference::Software;
    assert!(needs_restart(&base(), &next));

    let mut next = base();
    next.fps = 30;
    assert!(needs_restart(&base(), &next));

    let mut next = base();
    next.codec = norisk_ipc::ClipCodec::Av1;
    assert!(needs_restart(&base(), &next));
}

#[test]
fn every_audio_setting_the_pipeline_reads_once_forces_a_restart() {
    let mut next = base();
    next.microphone_denoise = !base().microphone_denoise;
    assert!(
        needs_restart(&base(), &next),
        "noise suppression is decided when the pipeline starts, so it has to restart",
    );

    let mut next = base();
    next.capture_microphone = !base().capture_microphone;
    assert!(needs_restart(&base(), &next));

    let mut next = base();
    next.microphone_mono = !base().microphone_mono;
    assert!(needs_restart(&base(), &next));

    let mut next = base();
    next.microphone_device_id = Some("another".into());
    assert!(needs_restart(&base(), &next));

    let mut next = base();
    next.excluded_audio_executable = Some("Spotify.exe".into());
    assert!(needs_restart(&base(), &next));
}

#[test]
fn bitrate_and_buffer_length_rebuild_the_pipeline() {
    let mut next = base();
    next.bitrate_kbps = 40_000;
    assert!(needs_restart(&base(), &next));

    let mut next = base();
    next.buffer_seconds = 60;
    assert!(needs_restart(&base(), &next));
}
