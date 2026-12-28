use norisk_share::{class_hash, Quality, SourceId};

#[test]
fn source_ids_round_trip_through_text() {
    for id in [SourceId::Window { hwnd: 0x1234, pid: 7, class: class_hash("GLFW30") }, SourceId::Screen(-5)] {
        assert_eq!(SourceId::parse(&id.key()), Some(id));
    }
    assert_eq!(SourceId::parse("tab:1"), None);
    assert_eq!(SourceId::parse("window:1"), None, "a window id carries its process and class");
    assert_eq!(SourceId::parse("window:1:2:3:4"), None);
    assert_ne!(class_hash("GLFW30"), class_hash("CabinetWClass"));
    assert_eq!(SourceId::parse(""), None);
}

#[test]
fn qualities_cap_size_rate_and_bitrate() {
    assert_eq!(Quality::from_index(2), Some(Quality::FullHd60));
    assert_eq!(Quality::from_index(3), None);
    assert_eq!(Quality::Hd30.cap(), (1280, 720));
    assert_eq!(Quality::FullHd60.fps(), 60);
    assert!(Quality::Hd30.bitrate() < Quality::FullHd30.bitrate());
}
