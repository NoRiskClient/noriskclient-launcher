#![cfg(windows)]

use norisk_capture::encoder::video::*;

#[test]
fn amd_is_never_asked_to_look_ahead() {
    for name in ["h264_amf", "hevc_amf", "av1_amf"] {
        assert!(
            !tuning_for(name).iter().any(|(key, _)| *key == "preanalysis"),
            "{name} would stall once its lookahead queue fills"
        );
    }
}

#[test]
fn amds_h264_encoder_is_never_asked_for_b_frames() {
    assert_eq!(b_frames_for("h264_amf"), 0);
    assert_eq!(b_frames_for("hevc_amf"), 0);
    assert_eq!(b_frames_for("h264_nvenc"), 2);
    assert_eq!(b_frames_for("h264_qsv"), 2);
    assert_eq!(b_frames_for("libx264"), 0);
}

#[test]
fn a_degenerate_gop_is_clamped_rather_than_zero() {
    assert_eq!(
        gop_frames(EncoderSettings {
            gop_seconds: 0.0,
            ..Default::default()
        }),
        1
    );
    assert_eq!(
        gop_frames(EncoderSettings {
            gop_seconds: 3600.0,
            ..Default::default()
        }),
        600
    );
}
