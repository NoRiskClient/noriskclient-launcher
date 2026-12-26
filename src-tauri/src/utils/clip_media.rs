use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[cfg(not(any(test, feature = "test-api")))]
use crate::config::{ProjectDirsExt, LAUNCHER_DIRECTORY};
use crate::error::{AppError, Result};
use crate::utils::clip_gif;
use crate::utils::file_names::plain;

pub const MAX_SONG_BYTES: u64 = 200 * 1024 * 1024;
pub const MAX_PICTURE_BYTES: u64 = 25 * 1024 * 1024;
pub const MAX_PICTURE_SIDE: u32 = 8192;
pub const STORED_PICTURE_SIDE: u32 = 1024;
pub const UNUSED_SHELTER: Duration = Duration::from_secs(2 * 24 * 60 * 60);

const NAME_LENGTH: usize = 32;
const LABEL_LENGTH: usize = 80;
const HEAD_BYTES: usize = 32;
const MOVING: &str = "moving.png";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaKind {
    Song,
    Picture,
}

impl MediaKind {
    pub fn extensions(self) -> &'static [&'static str] {
        match self {
            Self::Song => &["mp3", "m4a", "aac", "wav", "flac"],
            Self::Picture => &["png", "jpg", "jpeg", "webp", "gif"],
        }
    }

    fn stored_as(self) -> &'static [&'static str] {
        match self {
            Self::Song => self.extensions(),
            Self::Picture => &["png", MOVING],
        }
    }

    fn limit(self) -> u64 {
        match self {
            Self::Song => MAX_SONG_BYTES,
            Self::Picture => MAX_PICTURE_BYTES,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaFile {
    pub file: String,
    pub label: String,
    pub path: PathBuf,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<(u32, u32)>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub motion: Option<norisk_ipc::Motion>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FoundMedia {
    pub path: PathBuf,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub motion: Option<norisk_ipc::Motion>,
}

const STICKERS: [(&str, &[u8]); 12] = [
    ("heart", include_bytes!("../../stickers/heart.png")),
    ("star", include_bytes!("../../stickers/star.png")),
    ("crown", include_bytes!("../../stickers/crown.png")),
    ("trophy", include_bytes!("../../stickers/trophy.png")),
    ("fire", include_bytes!("../../stickers/fire.png")),
    ("bolt", include_bytes!("../../stickers/bolt.png")),
    ("boom", include_bytes!("../../stickers/boom.png")),
    ("skull", include_bytes!("../../stickers/skull.png")),
    ("eyes", include_bytes!("../../stickers/eyes.png")),
    ("laugh", include_bytes!("../../stickers/laugh.png")),
    ("shock", include_bytes!("../../stickers/shock.png")),
    ("cool", include_bytes!("../../stickers/cool.png")),
];

pub fn sticker(dir: &Path, name: &str) -> Result<MediaFile> {
    let (_, bytes) = STICKERS
        .iter()
        .find(|(known, _)| *known == name)
        .ok_or_else(|| AppError::Other(format!("there is no sticker called {name:?}")))?;
    let size = image::load_from_memory(bytes)
        .map(|picture| (picture.width(), picture.height()))
        .map_err(|e| AppError::Other(format!("the sticker {name} is damaged: {e}")))?;
    let file = keep(dir, bytes, "png")?;
    Ok(MediaFile { path: plain(dir.join(&file)), file, label: name.to_string(), size: Some(size), motion: None })
}

pub fn emoji(dir: &Path, picture: &str) -> Result<String> {
    use base64::Engine;

    if picture.len() as u64 > MAX_PICTURE_BYTES {
        return Err(problem("clips.editor.media.not_a_picture"));
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(picture)
        .map_err(|e| AppError::Other(format!("the emoji did not arrive whole: {e}")))?;
    let (png, _) = as_png(&bytes)?;
    keep(dir, &png, "png")
}

fn problem(key: &'static str) -> AppError {
    AppError::ClipMedia { key, limit: None }
}

pub fn media_dir() -> PathBuf {
    #[cfg(any(test, feature = "test-api"))]
    {
        return std::env::temp_dir().join("nrc-clip-media-test");
    }

    #[cfg(not(any(test, feature = "test-api")))]
    LAUNCHER_DIRECTORY.root_dir().join("clip-media")
}

pub fn import(dir: &Path, source: &Path, kind: MediaKind) -> Result<MediaFile> {
    let label = label_of(source);
    let bytes = read_limited(source, kind.limit())?;
    let (file, size, motion) = match kind {
        MediaKind::Song => {
            let extension = song_type(&bytes).ok_or_else(|| problem("clips.editor.media.not_a_song"))?;
            (keep(dir, &bytes, extension)?, None, None)
        }
        MediaKind::Picture if clip_gif::is_gif(&bytes) => {
            let sheet = clip_gif::unpack(&bytes)?;
            if sheet.motion.delays.len() == 1 {
                let size = sheet.picture.dimensions();
                (keep(dir, &png_of(sheet.picture)?, "png")?, Some(size), None)
            } else {
                let size = (sheet.motion.width, sheet.motion.height);
                (keep(dir, &clip_gif::write(&sheet)?, MOVING)?, Some(size), Some(sheet.motion))
            }
        }
        MediaKind::Picture => {
            let (png, size) = as_png(&bytes)?;
            (keep(dir, &png, "png")?, Some(size), None)
        }
    };
    Ok(MediaFile { path: plain(dir.join(&file)), file, label, size, motion })
}

pub fn stored(dir: &Path, file: &str, kind: MediaKind) -> Result<PathBuf> {
    let well_named = file.split_once('.').is_some_and(|(name, extension)| {
        name.len() == NAME_LENGTH
            && name.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
            && kind.stored_as().contains(&extension)
    });
    let path = dir.join(file);
    let there = well_named && std::fs::symlink_metadata(&path).is_ok_and(|found| found.is_file());
    if !there {
        return Err(problem(match kind {
            MediaKind::Song => "clips.editor.media.song_gone",
            MediaKind::Picture => "clips.editor.media.picture_gone",
        }));
    }
    Ok(plain(path))
}

pub fn found(dir: &Path, file: &str, kind: MediaKind) -> Result<FoundMedia> {
    let path = stored(dir, file, kind)?;
    if !file.ends_with(MOVING) {
        return Ok(FoundMedia { path, motion: None });
    }
    let motion = clip_gif::motion_of(&path).ok_or_else(|| problem("clips.editor.media.picture_gone"))?;
    Ok(FoundMedia { path, motion: Some(motion) })
}

pub fn tidy(dir: &Path, drafts: &Path) {
    let old: Vec<(PathBuf, String)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| {
            entry.metadata().is_ok_and(|found| {
                found.is_file()
                    && found
                        .modified()
                        .is_ok_and(|used| used.elapsed().is_ok_and(|age| age >= UNUSED_SHELTER))
            })
        })
        .filter_map(|entry| Some((entry.path(), entry.file_name().into_string().ok()?)))
        .collect();
    if old.is_empty() {
        return;
    }

    let Some(texts) = draft_texts(drafts) else {
        return;
    };
    let mut removed = 0;
    for (path, file) in old {
        if texts.iter().any(|text| text.contains(&file)) {
            continue;
        }
        match std::fs::remove_file(&path) {
            Ok(()) => removed += 1,
            Err(e) => log::warn!("Could not remove {}: {e}", path.display()),
        }
    }
    if removed > 0 {
        log::info!("Removed {removed} song(s) and picture(s) no draft uses any more");
    }
}

fn draft_texts(drafts: &Path) -> Option<Vec<String>> {
    let entries = match std::fs::read_dir(drafts) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Some(Vec::new()),
        Err(_) => return None,
    };
    let mut texts = Vec::new();
    for entry in entries {
        let path = entry.ok()?.path();
        if path.to_string_lossy().ends_with(".draft.json") {
            texts.push(String::from_utf8_lossy(&std::fs::read(&path).ok()?).into_owned());
        }
    }
    Some(texts)
}

fn label_of(source: &Path) -> String {
    let stem = source.file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default();
    stem.chars().filter(|letter| !letter.is_control()).take(LABEL_LENGTH).collect()
}

fn read_limited(source: &Path, limit: u64) -> Result<Vec<u8>> {
    let unreadable = |e: std::io::Error| {
        log::warn!("Could not read {}: {e}", source.display());
        problem("clips.editor.media.unreadable")
    };
    if !std::fs::metadata(source).map_err(unreadable)?.is_file() {
        return Err(problem("clips.editor.media.unreadable"));
    }
    let file = std::fs::File::open(source).map_err(unreadable)?;
    let mut bytes = Vec::new();
    file.take(limit + 1).read_to_end(&mut bytes).map_err(unreadable)?;
    if bytes.len() as u64 > limit {
        return Err(AppError::ClipMedia {
            key: "clips.editor.media.too_large",
            limit: Some((limit / 1024 / 1024) as u32),
        });
    }
    Ok(bytes)
}

pub fn song_type(bytes: &[u8]) -> Option<&'static str> {
    let tagged = tag_length(bytes);
    let head = bytes.get(tagged..)?;
    let head = &head[..head.len().min(HEAD_BYTES)];
    if head.len() < 12 {
        return None;
    }
    if head.starts_with(b"RIFF") && &head[8..12] == b"WAVE" {
        return Some("wav");
    }
    if head.starts_with(b"fLaC") {
        return Some("flac");
    }
    if &head[4..8] == b"ftyp" {
        return Some("m4a");
    }
    if head[0] == 0xFF && head[1] & 0xF6 == 0xF0 {
        return Some("aac");
    }
    let layer_three = head[0] == 0xFF && head[1] & 0xE6 == 0xE2;
    (tagged > 0 || layer_three).then_some("mp3")
}

fn tag_length(bytes: &[u8]) -> usize {
    if bytes.len() < 10 || !bytes.starts_with(b"ID3") {
        return 0;
    }
    let size = bytes[6..10].iter().fold(0usize, |size, byte| size << 7 | usize::from(byte & 0x7F));
    size + 10
}

fn as_png(bytes: &[u8]) -> Result<(Vec<u8>, (u32, u32))> {
    use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader};

    let unusable = |e: image::ImageError| {
        log::warn!("Could not decode the picture: {e}");
        problem("clips.editor.media.not_a_picture")
    };
    let open = || {
        let reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format().ok()?;
        matches!(reader.format(), Some(ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::WebP)).then_some(reader)
    };
    let not_a_picture = || problem("clips.editor.media.not_a_picture");
    let (width, height) = open().ok_or_else(not_a_picture)?.into_dimensions().map_err(unusable)?;
    if width == 0 || height == 0 {
        return Err(not_a_picture());
    }
    if width > MAX_PICTURE_SIDE || height > MAX_PICTURE_SIDE {
        return Err(AppError::ClipMedia {
            key: "clips.editor.media.too_many_pixels",
            limit: Some(MAX_PICTURE_SIDE),
        });
    }

    let mut decoder = open().ok_or_else(not_a_picture)?.into_decoder().map_err(unusable)?;
    let orientation = decoder.orientation().map_err(unusable)?;
    let mut picture = DynamicImage::from_decoder(decoder).map_err(unusable)?;
    picture.apply_orientation(orientation);
    if picture.width().max(picture.height()) > STORED_PICTURE_SIDE {
        picture = shrunk(picture);
    }

    let size = (picture.width(), picture.height());
    Ok((png_of(picture.into_rgba8())?, size))
}

fn png_of(picture: image::RgbaImage) -> Result<Vec<u8>> {
    let mut png = Vec::new();
    picture
        .write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)
        .map_err(|e| AppError::Other(format!("could not pack the picture: {e}")))?;
    Ok(png)
}

fn shrunk(picture: image::DynamicImage) -> image::DynamicImage {
    let mut pixels = picture.into_rgba32f();
    for pixel in pixels.pixels_mut() {
        for channel in 0..3 {
            pixel[channel] *= pixel[3];
        }
    }
    let mut small = image::DynamicImage::ImageRgba32F(pixels)
        .resize(STORED_PICTURE_SIDE, STORED_PICTURE_SIDE, image::imageops::FilterType::Triangle)
        .into_rgba32f();
    for pixel in small.pixels_mut() {
        for channel in 0..3 {
            pixel[channel] = if pixel[3] > 0.0 { (pixel[channel] / pixel[3]).clamp(0.0, 1.0) } else { 0.0 };
        }
    }
    image::DynamicImage::ImageRgba32F(small)
}

fn keep(dir: &Path, bytes: &[u8], extension: &str) -> Result<String> {
    let digest = Sha256::digest(bytes);
    let name: String = digest.iter().take(NAME_LENGTH / 2).map(|byte| format!("{byte:02x}")).collect();
    let file = format!("{name}.{extension}");
    let path = dir.join(&file);

    let failed = |e: std::io::Error| AppError::Other(format!("could not write {}: {e}", path.display()));
    std::fs::create_dir_all(dir).map_err(failed)?;
    let whole = std::fs::symlink_metadata(&path)
        .is_ok_and(|found| found.is_file() && found.len() == bytes.len() as u64);
    if whole {
        let touched = std::fs::File::options()
            .write(true)
            .open(&path)
            .and_then(|kept| kept.set_modified(SystemTime::now()));
        if let Err(e) = touched {
            log::warn!("Could not mark {} as used: {e}", path.display());
        }
        return Ok(file);
    }

    let mut part = tempfile::NamedTempFile::new_in(dir).map_err(failed)?;
    std::io::Write::write_all(&mut part, bytes).map_err(failed)?;
    part.persist(&path).map_err(|e| failed(e.error))?;
    Ok(file)
}
