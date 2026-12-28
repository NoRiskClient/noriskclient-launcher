#![cfg(windows)]

use norisk_capture::encoder::probe::*;
use ffmpeg_next::ffi as ff;
use norisk_capture::encoder::hw::av_error;
use norisk_ipc::ClipCodec;

#[test]
fn every_codec_offers_hardware_before_software() {
    for codec in ClipCodec::all() {
        let list = candidates(codec);
        let software_at = list.iter().position(|c| !c.hardware);
        assert_eq!(
            software_at,
            Some(list.len() - 1),
            "{codec:?} must list its software encoder last"
        );
    }
}

#[test]
fn only_an_nvenc_that_ffmpeg_calls_unimplemented_may_mean_an_old_driver() {
    let nvenc = &candidates(ClipCodec::H264)[0];
    let amf = &candidates(ClipCodec::H264)[1];
    let unimplemented = av_error(ff::AVERROR(ff::ENOSYS));

    assert!(maybe_driver_too_old(nvenc, &unimplemented), "FFmpeg said {unimplemented:?}");
    assert!(!maybe_driver_too_old(nvenc, &av_error(ff::AVERROR(ff::EINVAL))));
    assert!(!maybe_driver_too_old(amf, &unimplemented));
}
