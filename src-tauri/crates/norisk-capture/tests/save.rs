#![cfg(windows)]

use norisk_capture::engine::reserve_path;

#[test]
fn a_second_clip_in_the_same_second_does_not_overwrite_the_first() {
    let dir = std::env::temp_dir().join(format!("nrc-free-path-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");

    let first = reserve_path(&dir, "1788803479", "clip");
    assert_eq!(first.file_name().unwrap(), "1788803479_clip.mp4");
    std::fs::write(&first, b"x").expect("write");

    let second = reserve_path(&dir, "1788803479", "clip");
    assert_ne!(second, first, "the first clip must survive the second");
    assert_eq!(second.file_name().unwrap(), "1788803479_clip-2.mp4");
    std::fs::write(&second, b"x").expect("write");

    let third = reserve_path(&dir, "1788803479", "clip");
    assert_eq!(third.file_name().unwrap(), "1788803479_clip-3.mp4");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_second_clip_while_the_first_is_still_being_written_gets_its_own_name() {
    let dir = std::env::temp_dir().join(format!("nrc-reserve-path-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");

    let first = reserve_path(&dir, "1788803479", "clip");
    let second = reserve_path(&dir, "1788803479", "clip");

    assert_ne!(second, first, "both writers would share one temporary file");
    assert_eq!(second.file_name().unwrap(), "1788803479_clip-2.mp4");

    let _ = std::fs::remove_dir_all(&dir);
}
