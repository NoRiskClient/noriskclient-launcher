use ffmpeg_next::ffi as ff;

pub const TIME_BASE_DEN: i32 = 90_000;

pub const COLOR_PRIMARIES: ff::AVColorPrimaries = ff::AVColorPrimaries::AVCOL_PRI_BT709;
pub const COLOR_TRANSFER: ff::AVColorTransferCharacteristic =
    ff::AVColorTransferCharacteristic::AVCOL_TRC_BT709;
pub const COLOR_SPACE: ff::AVColorSpace = ff::AVColorSpace::AVCOL_SPC_BT709;
pub const COLOR_RANGE: ff::AVColorRange = ff::AVColorRange::AVCOL_RANGE_MPEG;
pub const CHROMA_LOCATION: ff::AVChromaLocation = ff::AVChromaLocation::AVCHROMA_LOC_LEFT;

pub fn av_error(code: i32) -> String {
    let mut buffer = [0 as std::ffi::c_char; ff::AV_ERROR_MAX_STRING_SIZE];
    unsafe {
        if ff::av_strerror(code, buffer.as_mut_ptr(), buffer.len()) < 0 {
            return format!("error {code}");
        }
        std::ffi::CStr::from_ptr(buffer.as_ptr())
            .to_string_lossy()
            .into_owned()
    }
}
