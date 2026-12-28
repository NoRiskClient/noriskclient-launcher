use std::path::Path;

use norisk_share::test_api::{download_url, library_path, sha256_hex, verify};

#[test]
fn urls_and_paths_follow_ciscos_scheme() {
    assert_eq!(download_url(), "http://ciscobinary.openh264.org/libopenh264-2.7.0-linux64.8.so.bz2");
    assert_eq!(library_path(Path::new("codecs")), Path::new("codecs").join("libopenh264-2.7.0-linux64.8.so"));
}

#[test]
fn only_the_pinned_binary_passes() {
    assert_eq!(sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    assert!(verify(b"not openh264").unwrap_err().contains("hash mismatch"));
}
