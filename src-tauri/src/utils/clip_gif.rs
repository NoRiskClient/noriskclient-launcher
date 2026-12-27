use std::io::Cursor;
use std::path::Path;

use image::codecs::gif::GifDecoder;
use image::{AnimationDecoder, RgbaImage};
use norisk_ipc::Motion;

use crate::error::{AppError, Result};
use crate::utils::clip_media::STORED_PICTURE_SIDE;

pub const MAX_SIDE: u32 = 2048;
pub const MAX_FRAMES: usize = 600;
pub const MAX_PIXELS: u64 = 250_000_000;
pub const SHEET_SIDE: u32 = 4096;

const SHORTEST_DELAY: u32 = 10;
const DEFAULT_DELAY: u32 = 100;
const MOTION: &str = "nrc-motion";

pub struct Sheet {
    pub picture: RgbaImage,
    pub motion: Motion,
}

fn refused(key: &'static str, limit: Option<u32>) -> AppError {
    AppError::ClipMedia { key, limit }
}

pub fn is_gif(bytes: &[u8]) -> bool {
    bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a")
}

struct Outline {
    size: (u32, u32),
    frames: usize,
    pixels: u64,
}

fn outline(bytes: &[u8]) -> Option<Outline> {
    let word = |at: usize| Some(u32::from(u16::from_le_bytes([*bytes.get(at)?, *bytes.get(at + 1)?])));
    let colours = |flags: u8| if flags & 0x80 == 0 { 0 } else { 3usize << ((flags & 7) + 1) };
    let after_blocks = |mut at: usize| {
        while let Some(&length) = bytes.get(at) {
            at += 1 + usize::from(length);
            if length == 0 {
                break;
            }
        }
        at
    };

    let size = (word(6)?, word(8)?);
    let screen = u64::from(size.0) * u64::from(size.1);
    let mut found = Outline { size, frames: 0, pixels: 0 };
    let mut at = 13 + colours(*bytes.get(10)?);
    loop {
        match bytes.get(at) {
            Some(0x21) => at = after_blocks(at + 2),
            Some(0x2C) => {
                let (Some(width), Some(height), Some(&flags)) = (word(at + 5), word(at + 7), bytes.get(at + 9)) else {
                    break;
                };
                found.frames += 1;
                found.pixels += screen.max(u64::from(width) * u64::from(height));
                at = after_blocks(at + 11 + colours(flags));
            }
            _ => break,
        }
    }
    Some(found)
}

pub fn cells(frames: usize, size: (u32, u32)) -> (u32, (u32, u32)) {
    let frames = frames.max(1) as u32;
    let longest = size.0.max(size.1).max(1);
    let mut side = longest.min(STORED_PICTURE_SIDE);
    loop {
        let fitted = |value: u32| ((u64::from(value) * u64::from(side) + u64::from(longest) / 2) / u64::from(longest)) as u32;
        let cell = (fitted(size.0).max(1), fitted(size.1).max(1));
        let columns = (SHEET_SIDE / cell.0).min(frames);
        if frames.div_ceil(columns) * cell.1 <= SHEET_SIDE || side == 1 {
            return (columns, cell);
        }
        side -= 1;
    }
}

pub fn unpack(bytes: &[u8]) -> Result<Sheet> {
    let unusable = |reason: String| {
        log::warn!("Could not decode the GIF: {reason}");
        refused("clips.editor.media.not_a_picture", None)
    };
    let found = outline(bytes).ok_or_else(|| unusable("the header is cut off".into()))?;
    if found.size.0 == 0 || found.size.1 == 0 || found.frames == 0 {
        return Err(unusable("it holds no picture".into()));
    }
    if found.size.0 > MAX_SIDE || found.size.1 > MAX_SIDE {
        return Err(refused("clips.editor.media.too_many_pixels", Some(MAX_SIDE)));
    }
    if found.frames > MAX_FRAMES || found.pixels > MAX_PIXELS {
        return Err(refused("clips.editor.media.gif_too_long", None));
    }

    let (columns, cell) = cells(found.frames, found.size);
    let decoder = GifDecoder::new(Cursor::new(bytes)).map_err(|e| unusable(e.to_string()))?;
    let mut pixels: Vec<u8> = Vec::new();
    let mut delays: Vec<u32> = Vec::new();
    let mut last: Option<RgbaImage> = None;
    for frame in decoder.into_frames().take(found.frames) {
        let frame = match frame {
            Ok(frame) => frame,
            Err(e) if delays.is_empty() => return Err(unusable(e.to_string())),
            Err(e) => {
                log::warn!("The GIF is damaged after {} pictures: {e}", delays.len());
                break;
            }
        };
        let (numerator, denominator) = frame.delay().numer_denom_ms();
        let delay = match numerator / denominator.max(1) {
            short if short <= SHORTEST_DELAY => DEFAULT_DELAY,
            delay => delay,
        };
        let frame = frame.into_buffer();
        if let (Some(shown), true) = (delays.last_mut(), last.as_ref() == Some(&frame)) {
            *shown += delay;
            continue;
        }
        let at = delays.len();
        let row = at / columns as usize;
        let sheet_row = columns as usize * cell.0 as usize * 4;
        if at % columns as usize == 0 {
            pixels.resize((row + 1) * cell.1 as usize * sheet_row, 0);
        }
        let small = shrunk(&frame, cell);
        let left = at % columns as usize * cell.0 as usize * 4;
        for (y, line) in small.chunks_exact(cell.0 as usize * 4).enumerate() {
            let start = (row * cell.1 as usize + y) * sheet_row + left;
            pixels[start..start + line.len()].copy_from_slice(line);
        }
        delays.push(delay);
        last = Some(frame);
    }

    let motion = Motion { columns, width: cell.0, height: cell.1, delays };
    let rows = (motion.delays.len() as u32).div_ceil(columns);
    let mut picture = RgbaImage::from_raw(columns * cell.0, rows * cell.1, pixels)
        .ok_or_else(|| unusable("it holds no picture".into()))?;
    if motion.delays.len() == 1 {
        picture = image::imageops::crop_imm(&picture, 0, 0, cell.0, cell.1).to_image();
    }
    Ok(Sheet { picture, motion })
}

fn shrunk(frame: &RgbaImage, size: (u32, u32)) -> Vec<u8> {
    if frame.dimensions() == size {
        return frame.as_raw().clone();
    }
    let across = shares(frame.width() as usize, size.0 as usize);
    let down = shares(frame.height() as usize, size.1 as usize);
    let stride = frame.width() as usize * 4;
    let mut out = Vec::with_capacity(size.0 as usize * size.1 as usize * 4);
    let mut sums = vec![[0f32; 4]; size.0 as usize];
    for (first_row, rows) in &down {
        sums.fill([0.0; 4]);
        for (line, tall) in frame.as_raw()[first_row * stride..].chunks_exact(stride).zip(rows) {
            for (sum, (first, columns)) in sums.iter_mut().zip(&across) {
                for (pixel, wide) in line[first * 4..].chunks_exact(4).zip(columns) {
                    let cover = f32::from(pixel[3]) * wide * tall;
                    for channel in 0..3 {
                        sum[channel] += f32::from(pixel[channel]) * cover;
                    }
                    sum[3] += cover;
                }
            }
        }
        for sum in &sums {
            let colour = |channel: usize| if sum[3] > 0.0 { (sum[channel] / sum[3]).round() as u8 } else { 0 };
            out.extend_from_slice(&[colour(0), colour(1), colour(2), sum[3].round() as u8]);
        }
    }
    out
}

fn shares(source: usize, target: usize) -> Vec<(usize, Vec<f32>)> {
    let ratio = source as f64 / target as f64;
    (0..target)
        .map(|at| {
            let (from, to) = (at as f64 * ratio, (at + 1) as f64 * ratio);
            let first = from.floor() as usize;
            let last = (to.ceil() as usize).clamp(first + 1, source);
            let covered = |cell: usize| (to.min((cell + 1) as f64) - from.max(cell as f64)).max(0.0);
            (first, (first..last).map(|cell| (covered(cell) / ratio) as f32).collect())
        })
        .collect()
}

pub fn write(sheet: &Sheet) -> Result<Vec<u8>> {
    let failed = |e: png::EncodingError| AppError::Other(format!("could not pack the GIF: {e}"));
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, sheet.picture.width(), sheet.picture.height());
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    encoder.add_text_chunk(MOTION.into(), serde_json::to_string(&sheet.motion)?).map_err(failed)?;
    let mut writer = encoder.write_header().map_err(failed)?;
    writer.write_image_data(sheet.picture.as_raw()).map_err(failed)?;
    writer.finish().map_err(failed)?;
    Ok(bytes)
}

pub fn motion_of(path: &Path) -> Option<Motion> {
    let file = std::fs::File::open(path).ok()?;
    let reader = png::Decoder::new(std::io::BufReader::new(file)).read_info().ok()?;
    let info = reader.info();
    let text = info.uncompressed_latin1_text.iter().find(|chunk| chunk.keyword == MOTION)?;
    let motion: Motion = serde_json::from_str(&text.text).ok()?;
    let known = motion.delays.len() <= MAX_FRAMES && info.width <= SHEET_SIDE && info.height <= SHEET_SIDE;
    (known && motion.fits((info.width, info.height))).then_some(motion)
}
