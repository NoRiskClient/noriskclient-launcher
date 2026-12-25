use std::path::Path;

use anyhow::{bail, Context, Result};

use crate::overlay::{to_yuv, Channel};
use crate::scale::Scaler;

pub const MAX_SIDE: u32 = 4096;

pub struct Picture {
    size: (usize, usize),
    planes: [Vec<u8>; 4],
}

pub fn load(path: &Path) -> Result<Picture> {
    let file = std::fs::File::open(path).with_context(|| format!("could not open {}", path.display()))?;
    let mut decoder = png::Decoder::new(std::io::BufReader::new(file));
    decoder.set_transformations(png::Transformations::normalize_to_color8() | png::Transformations::ALPHA);
    let mut reader = decoder
        .read_info()
        .with_context(|| format!("{} is not a usable PNG", path.display()))?;
    let (width, height) = (reader.info().width, reader.info().height);
    if width == 0 || height == 0 || width > MAX_SIDE || height > MAX_SIDE {
        bail!("{} is {width}x{height}, which is not a usable sticker", path.display());
    }
    let mut pixels = vec![0; reader.output_buffer_size()];
    let shape = reader
        .next_frame(&mut pixels)
        .with_context(|| format!("{} is damaged", path.display()))?;
    pixels.truncate(shape.buffer_size());
    let rgba: Vec<u8> = match shape.color_type {
        png::ColorType::Rgba => pixels,
        png::ColorType::GrayscaleAlpha => {
            pixels.chunks_exact(2).flat_map(|pair| [pair[0], pair[0], pair[0], pair[1]]).collect()
        }
        other => bail!("{} came out as {other:?}", path.display()),
    };
    Ok(Picture::new((width as usize, height as usize), &rgba))
}

impl Picture {
    pub fn new(size: (usize, usize), rgba: &[u8]) -> Self {
        let mut planes: [Vec<u8>; 4] = std::array::from_fn(|_| Vec::with_capacity(size.0 * size.1));
        for pixel in rgba.chunks_exact(4) {
            let alpha = u32::from(pixel[3]);
            for channel in 0..3 {
                planes[channel].push(((u32::from(pixel[channel]) * alpha + 127) / 255) as u8);
            }
            planes[3].push(pixel[3]);
        }
        Self { size, planes }
    }

    pub fn pressed(&self, width: usize, height: usize, channel: Channel) -> (Vec<u8>, Vec<u8>) {
        let (left, top, inner_width, inner_height) = contain(self.size, (width, height));
        let mut scaler = Scaler::new(self.size, (inner_width, inner_height));
        let scaled: [Vec<u8>; 4] = std::array::from_fn(|plane| {
            let mut out = vec![0; inner_width * inner_height];
            scaler.run(&self.planes[plane], self.size.0, &mut out, inner_width);
            out
        });

        let mut alpha = vec![0; width * height];
        let mut values = vec![0; width * height];
        for y in 0..inner_height {
            for x in 0..inner_width {
                let from = y * inner_width + x;
                let cover = scaled[3][from];
                if cover == 0 {
                    continue;
                }
                let full = |plane: usize| {
                    let value = (u32::from(scaled[plane][from]) * 255 + u32::from(cover) / 2) / u32::from(cover);
                    value.min(255)
                };
                let (luma, blue, red) = to_yuv(full(0) << 16 | full(1) << 8 | full(2));
                let to = (top + y) * width + left + x;
                alpha[to] = cover;
                values[to] = match channel {
                    Channel::Luma => luma,
                    Channel::Blue => blue,
                    Channel::Red => red,
                };
            }
        }
        (alpha, values)
    }
}

pub fn contain(source: (usize, usize), room: (usize, usize)) -> (usize, usize, usize, usize) {
    if source.0 == 0 || source.1 == 0 || room.0 == 0 || room.1 == 0 {
        return (0, 0, 0, 0);
    }
    let scale = (room.0 as f64 / source.0 as f64).min(room.1 as f64 / source.1 as f64);
    let fitted = |side: usize, room: usize| ((side as f64 * scale).round() as usize).clamp(1, room);
    let (width, height) = (fitted(source.0, room.0), fitted(source.1, room.1));
    ((room.0 - width) / 2, (room.1 - height) / 2, width, height)
}
