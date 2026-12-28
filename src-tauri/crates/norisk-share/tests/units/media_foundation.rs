use norisk_share::test_api::{nv12_to_rgba, starts_a_picture};

#[test]
fn a_keyframe_is_an_idr_slice_or_a_parameter_set() {
    assert!(starts_a_picture(&[0, 0, 0, 1, 0x67, 1, 2]));
    assert!(starts_a_picture(&[0, 0, 1, 0x65, 1]));
    assert!(!starts_a_picture(&[0, 0, 0, 1, 0x41, 1, 2]));
    assert!(!starts_a_picture(&[]));
}

#[test]
fn nv12_grey_and_white_convert_to_rgba() {
    let pitch = 4;
    let mut planes = vec![16u8; pitch * 2];
    planes[1] = 235;
    planes.extend_from_slice(&[128; 4]);
    let mut rgba = vec![0; 2 * 2 * 4];
    nv12_to_rgba(&planes, pitch, 2, 2, &mut rgba);
    assert_eq!(&rgba[..8], &[0, 0, 0, 255, 255, 255, 255, 255]);
}
