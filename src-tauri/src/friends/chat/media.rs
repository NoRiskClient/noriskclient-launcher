use super::{ChatAuth, ImageUpload};
use crate::error::{AppError, Result};
use crate::minecraft::api::share_api::{ShareApi, UploadRequest};
use base64::Engine;

pub const MAX_IMAGES: usize = 4;
pub const DEFAULT_MAX_IMAGE_BYTES: u64 = 10 * 1024 * 1024;

pub struct CheckedImage<'a> {
    pub name: &'a str,
    pub content_type: &'static str,
    pub bytes: Vec<u8>,
}

pub fn image_type(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("image/webp")
    } else {
        None
    }
}

pub fn check_images(images: &[ImageUpload], max_bytes: u64) -> Result<Vec<CheckedImage<'_>>> {
    if images.is_empty() || images.len() > MAX_IMAGES {
        return Err(AppError::InvalidInput(format!("Send between 1 and {} images", MAX_IMAGES)));
    }
    images
        .iter()
        .map(|image| {
            let bytes = base64::engine::general_purpose::STANDARD
                .decode(&image.data)
                .map_err(|_| AppError::InvalidInput("Image data is not valid".into()))?;
            if bytes.len() as u64 > max_bytes {
                return Err(AppError::InvalidInput(format!("Images can be at most {} MB", max_bytes / (1024 * 1024))));
            }
            let content_type = image_type(&bytes)
                .ok_or_else(|| AppError::InvalidInput("Only PNG, JPEG and WebP images can be sent".into()))?;
            Ok(CheckedImage { name: &image.name, content_type, bytes })
        })
        .collect()
}

pub async fn upload_images(auth: &ChatAuth, images: &[ImageUpload]) -> Result<Vec<String>> {
    let max_bytes = ShareApi::limits(auth.is_experimental)
        .await
        .ok()
        .and_then(|limits| limits.max_image_bytes)
        .unwrap_or(DEFAULT_MAX_IMAGE_BYTES);
    let mut ids = Vec::new();
    for image in check_images(images, max_bytes)? {
        let size = image.bytes.len() as u64;
        let ticket = ShareApi::start_upload(
            &auth.token,
            auth.is_experimental,
            &UploadRequest { kind: "image", content_type: image.content_type, size_bytes: size as i64, name: image.name },
        )
        .await?;
        ShareApi::put_file(&ticket, size, image.bytes.into()).await?;
        ids.push(ShareApi::complete_upload(&auth.token, auth.is_experimental, &ticket.id).await?.id);
    }
    Ok(ids)
}
