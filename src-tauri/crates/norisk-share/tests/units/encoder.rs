use norisk_share::test_api::{pair, with_parameter_sets};

#[test]
fn keyframes_without_sps_get_the_sequence_header() {
    let header = [0, 0, 0, 1, 0x67, 1, 0, 0, 0, 1, 0x68, 2];
    let idr = vec![0, 0, 0, 1, 0x65, 9];
    assert_eq!(with_parameter_sets(idr.clone(), true, &header), [&header[..], &idr[..]].concat());
    assert_eq!(with_parameter_sets(idr.clone(), false, &header), idr);
    let full = [&header[..], &idr[..]].concat();
    assert_eq!(with_parameter_sets(full.clone(), true, &header), full);
    assert_eq!(with_parameter_sets(idr.clone(), true, &[]), idr);
}

#[test]
fn frame_size_and_rate_pack_high_then_low() {
    assert_eq!(pair(1920, 1080), (1920u64 << 32) | 1080);
}
