use norisk_share::test_api::parse_wants;
use norisk_share::Layer;

#[test]
fn wants_name_the_layers_anyone_watches() {
    assert_eq!(parse_wants(b"layers:h,l"), Some([true, true]));
    assert_eq!(parse_wants(b"layers:l"), Some([false, true]));
    assert_eq!(parse_wants(b"layers:"), Some([false, false]));
    assert_eq!(parse_wants(b"high"), None);
}

#[test]
fn rids_map_back_to_layers() {
    assert_eq!(Layer::from_rid(Some(Layer::Low.rid())), Some(Layer::Low));
    assert_eq!(Layer::from_rid(None), None);
    assert_eq!(Layer::from_rid(Some("x".into())), None);
}
