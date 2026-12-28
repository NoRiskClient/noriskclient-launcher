use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use image::{DynamicImage, ImageFormat};
use noriskclient_launcher_v3_lib::error::AppError;
use noriskclient_launcher_v3_lib::utils::mc_utils::ensure_minecraft_skin;
use std::io::Cursor;

fn encoded_image(width: u32, height: u32, format: ImageFormat) -> Vec<u8> {
    let mut bytes = Cursor::new(Vec::new());
    DynamicImage::new_rgb8(width, height)
        .write_to(&mut bytes, format)
        .unwrap();
    bytes.into_inner()
}

fn is_rejected(bytes: &[u8]) -> bool {
    matches!(
        ensure_minecraft_skin(&BASE64.encode(bytes)),
        Err(AppError::InvalidSkinImage)
    )
}

#[test]
fn both_minecraft_skin_sizes_are_accepted() {
    assert!(!is_rejected(&encoded_image(64, 64, ImageFormat::Png)));
    assert!(!is_rejected(&encoded_image(64, 32, ImageFormat::Png)));
}

#[test]
fn other_sizes_are_rejected() {
    assert!(is_rejected(&encoded_image(128, 128, ImageFormat::Png)));
    assert!(is_rejected(&encoded_image(32, 64, ImageFormat::Png)));
}

#[test]
fn files_that_are_no_intact_png_are_rejected() {
    let png = encoded_image(64, 64, ImageFormat::Png);
    assert!(is_rejected(&png[..png.len() / 2]));
    assert!(is_rejected(&encoded_image(64, 64, ImageFormat::Bmp)));
    assert!(is_rejected(b"<!DOCTYPE html>"));
    assert!(is_rejected(b""));
}
