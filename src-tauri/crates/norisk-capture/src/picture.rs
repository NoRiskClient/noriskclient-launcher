use std::path::Path;

use anyhow::{bail, Context, Result};

pub const MAX_SIDE: u32 = 4096;

pub fn pixels_of(path: &Path) -> Result<((usize, usize), Vec<u8>)> {
    let file = std::fs::File::open(path).with_context(|| format!("could not open {}", path.display()))?;
    let mut decoder = png::Decoder::new(std::io::BufReader::new(file));
    decoder.set_transformations(png::Transformations::normalize_to_color8() | png::Transformations::ALPHA);
    let mut reader = decoder
        .read_info()
        .with_context(|| format!("{} is not a usable PNG", path.display()))?;
    let (width, height) = (reader.info().width, reader.info().height);
    if width == 0 || height == 0 || width > MAX_SIDE || height > MAX_SIDE {
        bail!("{} is {width}x{height}, which is not a usable picture", path.display());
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
