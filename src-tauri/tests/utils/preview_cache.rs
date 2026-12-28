use image::{Rgba, RgbaImage};
use noriskclient_launcher_v3_lib::utils::preview_cache::{create_icon_thumbnail, preview_cache_key, PreviewSource};
use std::path::PathBuf;

const ICON_SIZE: u32 = 256;

fn shrink(width: u32, height: u32, file: &str) -> (tempfile::TempDir, PathBuf, bool) {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join(file);
    let target = dir.path().join("small.png");
    let image = RgbaImage::from_pixel(width, height, Rgba([200, 40, 40, 0]));
    image.save(&source).unwrap();
    let created = create_icon_thumbnail(&source, &target, ICON_SIZE).unwrap();
    (dir, target, created)
}

#[test]
fn a_large_icon_is_shrunk_and_stays_transparent() {
    let (_dir, target, created) = shrink(1000, 1000, "icon.png");
    assert!(created);
    let small = image::open(target).unwrap().to_rgba8();
    assert_eq!(small.dimensions(), (ICON_SIZE, ICON_SIZE));
    assert_eq!(small.get_pixel(10, 10)[3], 0);
}

#[test]
fn a_wide_icon_still_fills_its_square() {
    let (_dir, target, created) = shrink(2000, 1000, "icon.png");
    assert!(created);
    assert_eq!(image::image_dimensions(target).unwrap(), (2 * ICON_SIZE, ICON_SIZE));
}

#[test]
fn small_icons_and_texture_strips_are_left_alone() {
    assert!(!shrink(64, 64, "icon.png").2);
    assert!(!shrink(16, 1024, "strip.png").2);
}

#[test]
fn a_gif_keeps_its_animation() {
    assert!(!shrink(500, 500, "icon.gif").2);
}

fn source(modified_ms: u128, size: u64) -> PreviewSource<'static> {
    PreviewSource { path: "C:/shots/a.png", modified_ms, size }
}

#[test]
fn the_same_file_and_size_give_the_same_key() {
    assert_eq!(preview_cache_key(&source(1, 10), 480, 270, 75), preview_cache_key(&source(1, 10), 480, 270, 75));
}

#[test]
fn a_changed_file_gets_a_new_key() {
    let base = preview_cache_key(&source(1, 10), 480, 270, 75);
    assert_ne!(base, preview_cache_key(&source(2, 10), 480, 270, 75));
    assert_ne!(base, preview_cache_key(&source(1, 11), 480, 270, 75));
}

#[test]
fn another_preview_size_or_quality_gets_a_new_key() {
    let base = preview_cache_key(&source(1, 10), 480, 270, 75);
    assert_ne!(base, preview_cache_key(&source(1, 10), 960, 540, 75));
    assert_ne!(base, preview_cache_key(&source(1, 10), 480, 270, 90));
}

#[test]
fn another_file_gets_a_new_key() {
    let other = PreviewSource { path: "C:/shots/b.png", modified_ms: 1, size: 10 };
    assert_ne!(preview_cache_key(&source(1, 10), 480, 270, 75), preview_cache_key(&other, 480, 270, 75));
}
