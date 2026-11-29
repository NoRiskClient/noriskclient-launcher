#![cfg(windows)]

use norisk_capture::engine::encoders_to_try;

#[test]
fn a_failing_newer_codec_falls_back_to_h264_hardware_and_never_to_its_own_software_encoder() {
    use norisk_ipc::{ClipCodec, EncoderCapability, EncoderPreference};

    let capability = |codec, encoder, hardware| EncoderCapability {
        codec,
        encoder,
        available: true,
        hardware,
        detail: None,
        driver_too_old: false,
    };
    let matrix = [
        capability(ClipCodec::H264, EncoderPreference::Nvenc, true),
        capability(ClipCodec::H264, EncoderPreference::Software, false),
        capability(ClipCodec::H265, EncoderPreference::Nvenc, true),
        capability(ClipCodec::H265, EncoderPreference::Amf, true),
        capability(ClipCodec::H265, EncoderPreference::Software, false),
        capability(ClipCodec::Av1, EncoderPreference::Nvenc, true),
        capability(ClipCodec::Av1, EncoderPreference::Software, false),
    ];

    assert_eq!(
        encoders_to_try(&matrix, (ClipCodec::H265, EncoderPreference::Nvenc)),
        vec![
            (ClipCodec::H265, EncoderPreference::Nvenc),
            (ClipCodec::H265, EncoderPreference::Amf),
            (ClipCodec::H264, EncoderPreference::Nvenc),
            (ClipCodec::H264, EncoderPreference::Software),
        ]
    );
    assert_eq!(
        encoders_to_try(&matrix, (ClipCodec::Av1, EncoderPreference::Nvenc)),
        vec![
            (ClipCodec::Av1, EncoderPreference::Nvenc),
            (ClipCodec::H264, EncoderPreference::Nvenc),
            (ClipCodec::H264, EncoderPreference::Software),
        ]
    );
    assert_eq!(
        encoders_to_try(&matrix, (ClipCodec::H265, EncoderPreference::Software)),
        vec![
            (ClipCodec::H265, EncoderPreference::Software),
            (ClipCodec::H265, EncoderPreference::Nvenc),
            (ClipCodec::H265, EncoderPreference::Amf),
            (ClipCodec::H264, EncoderPreference::Nvenc),
            (ClipCodec::H264, EncoderPreference::Software),
        ]
    );
    assert_eq!(
        encoders_to_try(&matrix, (ClipCodec::H264, EncoderPreference::Software)),
        vec![
            (ClipCodec::H264, EncoderPreference::Software),
            (ClipCodec::H264, EncoderPreference::Nvenc),
        ]
    );
}
