use std::path::Path;

use anyhow::{bail, Context, Result};
use norisk_ipc::Motion;

use crate::overlay::{to_yuv, Channel};
use crate::scale::Scaler;

pub const MAX_SIDE: u32 = 4096;

pub struct Picture {
    size: (usize, usize),
    planes: [Vec<u8>; 4],
}

pub struct Sheet {
    size: (usize, usize),
    rgba: Vec<u8>,
    motion: Motion,
}

pub struct Cell {
    size: (usize, usize),
    planes: [Vec<u8>; 4],
}

impl Cell {
    pub fn pressed(&self, width: usize, height: usize, channel: Channel) -> (Vec<u8>, Vec<u8>) {
        let (left, top, inner_width, inner_height) = contain(self.size, (width, height));
        let mut scaler = Scaler::new(self.size, (inner_width, inner_height));
        let mut placed = |plane: usize| {
            let mut out = vec![0; width * height];
            scaler.run(&self.planes[plane], self.size.0, &mut out[top * width + left..], width);
            out
        };
        let alpha = placed(3);
        let mut values = placed(match channel {
            Channel::Luma => 0,
            Channel::Blue => 1,
            Channel::Red => 2,
        });
        for (value, &cover) in values.iter_mut().zip(&alpha) {
            if cover > 0 && cover < u8::MAX {
                let cover = u32::from(cover);
                *value = ((u32::from(*value) * 255 + cover / 2) / cover).min(255) as u8;
            }
        }
        (alpha, values)
    }
}

pub enum Art {
    Still(Picture),
    Moving(Sheet),
}

pub fn load(path: &Path, motion: Option<&Motion>) -> Result<Art> {
    let (size, rgba) = pixels_of(path)?;
    let Some(motion) = motion else {
        return Ok(Art::Still(Picture::new(size, &rgba)));
    };
    if !motion.fits((size.0 as u32, size.1 as u32)) {
        bail!("{} does not hold {} pictures of {}x{}", path.display(), motion.delays.len(), motion.width, motion.height);
    }
    Ok(Art::Moving(Sheet { size, rgba, motion: motion.clone() }))
}

impl Sheet {
    pub fn cell(&self, frame: usize) -> Cell {
        let frame = frame.min(self.motion.delays.len() - 1);
        let columns = self.motion.columns as usize;
        let (width, height) = (self.motion.width as usize, self.motion.height as usize);
        let (left, top) = (frame % columns * width, frame / columns * height);
        let mut planes: [Vec<u8>; 4] = std::array::from_fn(|_| Vec::with_capacity(width * height));
        for y in top..top + height {
            let start = (y * self.size.0 + left) * 4;
            for pixel in self.rgba[start..start + width * 4].chunks_exact(4) {
                let alpha = u32::from(pixel[3]);
                let (luma, blue, red) = to_yuv(u32::from_be_bytes([0, pixel[0], pixel[1], pixel[2]]));
                for (plane, value) in planes.iter_mut().zip([luma, blue, red]) {
                    plane.push(((u32::from(value) * alpha + 127) / 255) as u8);
                }
                planes[3].push(pixel[3]);
            }
        }
        Cell { size: (width, height), planes }
    }

    pub fn frame_at(&self, seconds: f64) -> usize {
        self.motion.frame_at(seconds)
    }
}

fn pixels_of(path: &Path) -> Result<((usize, usize), Vec<u8>)> {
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
    Ok(((width as usize, height as usize), rgba))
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
