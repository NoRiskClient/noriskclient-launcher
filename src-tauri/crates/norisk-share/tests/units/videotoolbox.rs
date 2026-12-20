use norisk_share::test_api::bgra_to_rgba;
use norisk_share::{Decoder, LatestFrame, SystemDecoder};

#[test]
fn swizzles_bgra_rows_with_padding() {
    let source = [1, 2, 3, 0, 9, 9, 4, 5, 6, 0, 9, 9];
    let mut rgba = [0u8; 8];
    bgra_to_rgba(&source, 6, 1, &mut rgba);
    assert_eq!(rgba, [3, 2, 1, 255, 6, 5, 4, 255]);
}

#[test]
fn parameter_sets_without_slices_produce_no_frame() {
    let mut decoder = SystemDecoder::new().unwrap();
    let latest = LatestFrame::default();
    assert_eq!(decoder.decode(&[0, 0, 0, 1, 0x09, 0xf0], &latest), Ok(false));
}
