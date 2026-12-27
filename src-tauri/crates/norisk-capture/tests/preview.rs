#![cfg(any(windows, target_os = "linux"))]

use norisk_capture::preview::{fresh_preview_dir, start_with_picture, sweep_stale, write_wav};

#[test]
fn two_requests_never_share_or_wipe_each_others_folder() {
    let first = fresh_preview_dir().unwrap();
    std::fs::write(first.join("a.wav"), b"x").unwrap();
    let second = fresh_preview_dir().unwrap();

    assert_ne!(first, second);
    assert!(first.join("a.wav").exists(), "a newer request deleted an older preview");

    let _ = std::fs::remove_dir_all(&first);
    let _ = std::fs::remove_dir_all(&second);
}

#[test]
fn only_old_previews_are_swept() {
    let root = std::env::temp_dir().join(format!("nrc-preview-sweep-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("recent")).unwrap();

    sweep_stale(&root, std::time::Duration::from_secs(3600));
    assert!(root.join("recent").exists());

    std::thread::sleep(std::time::Duration::from_millis(50));
    sweep_stale(&root, std::time::Duration::from_millis(10));
    assert!(!root.join("recent").exists());

    let _ = std::fs::remove_dir_all(&root);
}

fn parse_header(bytes: &[u8]) -> (u16, u32, u16, u32) {
    let channels = u16::from_le_bytes([bytes[22], bytes[23]]);
    let rate = u32::from_le_bytes([bytes[24], bytes[25], bytes[26], bytes[27]]);
    let bits = u16::from_le_bytes([bytes[34], bytes[35]]);
    let data = u32::from_le_bytes([bytes[40], bytes[41], bytes[42], bytes[43]]);
    (channels, rate, bits, data)
}

fn round_trip(samples: &[f32]) -> Vec<i16> {
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let tag = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!("nrc-wav-{tag}.wav"));
    write_wav(&path, samples, 48_000, 2).unwrap();
    let bytes = std::fs::read(&path).unwrap();
    let _ = std::fs::remove_file(&path);

    bytes[44..]
        .chunks_exact(2)
        .map(|pair| i16::from_le_bytes([pair[0], pair[1]]))
        .collect()
}

#[test]
fn the_header_says_what_the_file_holds() {
    let path = std::env::temp_dir().join("nrc-wav-header.wav");
    write_wav(&path, &[0.0; 8], 48_000, 2).unwrap();
    let bytes = std::fs::read(&path).unwrap();
    let _ = std::fs::remove_file(&path);

    assert_eq!(&bytes[0..4], b"RIFF");
    assert_eq!(&bytes[8..12], b"WAVE");
    assert_eq!(parse_header(&bytes), (2, 48_000, 16, 16));
    assert_eq!(bytes.len(), 44 + 16);
}

#[test]
fn silence_stays_silent() {
    assert!(round_trip(&[0.0; 16]).iter().all(|s| *s == 0));
}

#[test]
fn the_loudest_sample_does_not_wrap_around() {
    let out = round_trip(&[1.0, -1.0]);
    assert_eq!(out[0], 32_767);
    assert_eq!(out[1], -32_768);
}

#[test]
fn anything_past_full_scale_is_clamped_rather_than_wrapped() {
    let out = round_trip(&[2.5, -2.5]);
    assert_eq!(out[0], 32_767);
    assert_eq!(out[1], -32_768);
}

#[test]
fn ordinary_samples_keep_their_level() {
    let out = round_trip(&[0.5, -0.5]);
    assert!((out[0] as f32 / 32_767.0 - 0.5).abs() < 0.001);
    assert!((out[1] as f32 / 32_768.0 + 0.5).abs() < 0.001);
}

#[test]
fn sound_from_before_or_after_the_first_picture_is_lined_up_with_it() {
    let recorded = vec![0.1, 0.1, 0.2, 0.2, 0.3, 0.3];
    for (first, wanted) in [
        (0, vec![0.1, 0.1, 0.2, 0.2, 0.3, 0.3]),
        (-2, vec![0.3, 0.3]),
        (-9, vec![]),
        (1, vec![0.0, 0.0, 0.1, 0.1, 0.2, 0.2, 0.3, 0.3]),
    ] {
        let mut samples = recorded.clone();
        start_with_picture(&mut samples, first);
        assert_eq!(samples, wanted, "first sample at {first}");
    }
}
