use norisk_ipc::{select_encoder, ClipCodec, EncoderCapability, EncoderPreference};

fn cap(
    codec: ClipCodec,
    encoder: EncoderPreference,
    hardware: bool,
    available: bool,
) -> EncoderCapability {
    EncoderCapability {
        codec,
        encoder,
        available,
        hardware,
        detail: None,
        driver_too_old: false,
    }
}

fn machine(usable: &[(ClipCodec, EncoderPreference)]) -> Vec<EncoderCapability> {
    let mut matrix = Vec::new();
    for codec in ClipCodec::all() {
        for (encoder, hardware) in [
            (EncoderPreference::Nvenc, true),
            (EncoderPreference::Amf, true),
            (EncoderPreference::QuickSync, true),
            (EncoderPreference::Software, false),
        ] {
            matrix.push(cap(
                codec,
                encoder,
                hardware,
                usable.contains(&(codec, encoder)),
            ));
        }
    }
    matrix
}

fn modern_nvidia() -> Vec<EncoderCapability> {
    machine(&[
        (ClipCodec::H264, EncoderPreference::Nvenc),
        (ClipCodec::H264, EncoderPreference::Software),
        (ClipCodec::H265, EncoderPreference::Nvenc),
        (ClipCodec::H265, EncoderPreference::Software),
        (ClipCodec::Av1, EncoderPreference::Nvenc),
        (ClipCodec::Av1, EncoderPreference::Software),
    ])
}

#[test]
fn an_available_choice_is_used_as_asked() {
    for codec in ClipCodec::all() {
        assert_eq!(
            select_encoder(codec, EncoderPreference::Nvenc, &modern_nvidia()),
            Some((codec, EncoderPreference::Nvenc)),
            "{codec:?}"
        );
    }
}

#[test]
fn a_codec_the_gpu_cannot_do_falls_back_to_hardware_not_to_the_processor() {
    let older_card = machine(&[
        (ClipCodec::H264, EncoderPreference::Nvenc),
        (ClipCodec::H264, EncoderPreference::Software),
        (ClipCodec::H265, EncoderPreference::Nvenc),
        (ClipCodec::H265, EncoderPreference::Software),
        (ClipCodec::Av1, EncoderPreference::Software),
    ]);

    assert_eq!(
        select_encoder(ClipCodec::Av1, EncoderPreference::Auto, &older_card),
        Some((ClipCodec::H264, EncoderPreference::Nvenc))
    );
}

#[test]
fn the_hardware_fallback_prefers_h264() {
    let card = machine(&[
        (ClipCodec::H264, EncoderPreference::Amf),
        (ClipCodec::H265, EncoderPreference::Amf),
    ]);

    assert_eq!(
        select_encoder(ClipCodec::Av1, EncoderPreference::Auto, &card),
        Some((ClipCodec::H264, EncoderPreference::Amf)),
    );
}

#[test]
fn a_machine_without_hardware_records_h264_on_the_processor_because_it_is_the_lightest() {
    let cpu_only = machine(&[
        (ClipCodec::H264, EncoderPreference::Software),
        (ClipCodec::H265, EncoderPreference::Software),
    ]);

    assert_eq!(
        select_encoder(ClipCodec::H265, EncoderPreference::Auto, &cpu_only),
        Some((ClipCodec::H264, EncoderPreference::Software))
    );
}

#[test]
fn a_machine_without_hardware_or_h264_still_records_what_it_can() {
    let cpu_only = machine(&[(ClipCodec::H265, EncoderPreference::Software)]);

    assert_eq!(
        select_encoder(ClipCodec::Av1, EncoderPreference::Auto, &cpu_only),
        Some((ClipCodec::H265, EncoderPreference::Software))
    );
}

#[test]
fn an_explicit_processor_choice_is_honoured_over_hardware() {
    assert_eq!(
        select_encoder(ClipCodec::H265, EncoderPreference::Software, &modern_nvidia()),
        Some((ClipCodec::H265, EncoderPreference::Software))
    );
}

#[test]
fn a_vendor_that_is_not_present_falls_back_within_the_codec() {
    assert_eq!(
        select_encoder(ClipCodec::H264, EncoderPreference::Amf, &modern_nvidia()),
        Some((ClipCodec::H264, EncoderPreference::Nvenc))
    );
}

#[test]
fn a_machine_that_can_encode_nothing_selects_nothing() {
    assert_eq!(
        select_encoder(ClipCodec::H264, EncoderPreference::Auto, &machine(&[])),
        None
    );
    assert_eq!(select_encoder(ClipCodec::H264, EncoderPreference::Auto, &[]), None);
}

#[test]
fn an_impossible_processor_request_still_records() {
    let gpu_only = machine(&[(ClipCodec::H264, EncoderPreference::Nvenc)]);

    assert_eq!(
        select_encoder(ClipCodec::H264, EncoderPreference::Software, &gpu_only),
        Some((ClipCodec::H264, EncoderPreference::Nvenc))
    );
}
