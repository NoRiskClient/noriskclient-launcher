#![cfg(windows)]

use norisk_capture::capture::hook::info::*;

#[test]
fn an_unknown_capture_type_is_rejected_rather_than_transmuted() {
    let mut info = HookInfo {
        capture_type: 7,
        ..Default::default()
    };
    assert_eq!(info.capture_type(), None);

    info.capture_type = 1;
    assert_eq!(info.capture_type(), Some(CaptureType::Texture));
}

#[test]
fn only_the_major_version_has_to_match() {
    let mut info = HookInfo {
        hook_ver_major: HOOK_VER_MAJOR,
        hook_ver_minor: HOOK_VER_MINOR + 3,
        ..Default::default()
    };
    assert!(info.version_matches(), "a newer minor is still compatible");

    info.hook_ver_major = HOOK_VER_MAJOR + 1;
    assert!(!info.version_matches());
}
