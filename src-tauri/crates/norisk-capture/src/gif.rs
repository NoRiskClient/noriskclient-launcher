use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use ffmpeg_next::ffi as ff;

use crate::codec::{planar_420, shown_at, Decoder, Frame};
use crate::av::TIME_BASE_DEN;

pub const MAX_WIDTH: u32 = 400;
const TARGET_FPS: u32 = 12;
const MAX_SECONDS: u32 = 10;
const QUANTISE_SPEED: i32 = 10;

#[derive(Debug, Clone)]
pub struct GifResult {
    pub path: PathBuf,
    pub width: u32,
    pub height: u32,
    pub frames: u32,
    pub duration_seconds: f64,
    pub size_bytes: u64,
    pub truncated: bool,
}

pub fn fit(width: u32, height: u32) -> (u32, u32) {
    if width <= MAX_WIDTH {
        return (width.max(1), height.max(1));
    }
    let scaled = (height as u64 * MAX_WIDTH as u64 / width.max(1) as u64) as u32;
    (MAX_WIDTH, scaled.max(1))
}

const EDIT_KBPS: u32 = 20_000;
const RENDER_SHARE: u32 = 7;
const SHARES: u32 = 10;

struct Rendered(PathBuf);

impl Rendered {
    fn reserve() -> Self {
        static NUMBER: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let number = NUMBER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        Self(std::env::temp_dir().join(format!("nrc-gif-{}-{number}.mp4", std::process::id())))
    }
}

impl Drop for Rendered {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

pub fn to_edited_gif(
    mut edit: norisk_ipc::ExportVerticalRequest,
    destination: &Path,
    progress: impl Fn(u32, u32) -> Result<()>,
) -> Result<GifResult> {
    let rendered = Rendered::reserve();
    let start = edit.start_seconds.unwrap_or(0.0);
    let spare = if edit.transitions.is_empty() { 1.0 } else { 1.0 + crate::join::LONGEST_SECONDS };
    let reach = reach(&edit, start, f64::from(MAX_SECONDS) + spare);
    let end = match edit.end_seconds {
        Some(end) => end,
        None => crate::trim::read(&edit.source)?.duration_seconds(),
    };
    if reach < end {
        edit.fade_out_seconds = 0.0;
    }
    edit.end_seconds = Some(end.min(reach));
    edit.destination = rendered.0.clone();
    edit.bitrate_kbps = Some(EDIT_KBPS);
    edit.max_bytes = None;
    edit.music = None;
    edit.keep_tracks = false;

    crate::render::render(&edit, |done, total| {
        progress(done * RENDER_SHARE, total * SHARES)
    })?;
    to_gif(&rendered.0, destination, |done, total| {
        progress(total * RENDER_SHARE + done * (SHARES - RENDER_SHARE), total * SHARES)
    })
}

pub fn reach(edit: &norisk_ipc::ExportVerticalRequest, start: f64, seconds: f64) -> f64 {
    let second = f64::from(TIME_BASE_DEN);
    let from = norisk_ipc::ticks_at(0, start, i64::from(TIME_BASE_DEN));
    let mut left = seconds * second;
    for piece in crate::pace::Pace::new(edit, 0, from, i64::MAX / 4).pieces(from, i64::MAX / 4) {
        let shown = (piece.to - piece.from) as f64 / piece.rate;
        if shown >= left {
            return (piece.from as f64 + left * piece.rate) / second;
        }
        left -= shown;
    }
    f64::MAX
}

pub fn to_gif(
    source: &Path,
    destination: &Path,
    progress: impl Fn(u32, u32) -> Result<()>,
) -> Result<GifResult> {
    let clip = crate::trim::read(source)?;

    let delay = ((100.0 / TARGET_FPS as f64).round() as u16).max(2);

    let (width, height) = fit(clip.track.width, clip.track.height);

    log::info!(
        "Turning {} ({}x{} at {} fps) into a {width}x{height} GIF, one frame every {} ms",
        source.display(),
        clip.track.width,
        clip.track.height,
        clip.track.fps,
        delay as u32 * 10,
    );

    let (written, filled, truncated) = crate::writer::staged(destination, |part| {
        encode(&clip, part, (width, height), delay, &progress)
    })?;

    let size_bytes = std::fs::metadata(destination)
        .map(|meta| meta.len())
        .unwrap_or(0);
    let duration_seconds = filled as f64 * delay as f64 / 100.0;

    if truncated {
        log::info!("The clip is longer than {MAX_SECONDS}s; the GIF holds its first {written} frames");
    }
    log::info!(
        "Wrote {} ({written} frames, {:.1} MB)",
        destination.display(),
        size_bytes as f64 / 1e6,
    );

    Ok(GifResult {
        path: destination.to_path_buf(),
        width,
        height,
        frames: written,
        duration_seconds,
        size_bytes,
        truncated,
    })
}

fn encode(
    clip: &crate::trim::SourceClip,
    destination: &Path,
    (width, height): (u32, u32),
    delay: u16,
    progress: &impl Fn(u32, u32) -> Result<()>,
) -> Result<(u32, u32, bool)> {
    let budget = MAX_SECONDS * 100 / delay as u32;
    let mut pacer = Pacer::new(delay);

    let file = std::fs::File::create(destination)
        .with_context(|| format!("could not create {}", destination.display()))?;
    let mut writer = std::io::BufWriter::new(file);
    let mut encoder = gif::Encoder::new(&mut writer, width as u16, height as u16, &[])
        .context("could not start the GIF")?;
    encoder
        .set_repeat(gif::Repeat::Infinite)
        .context("could not mark the GIF as looping")?;

    let mut decoder = Decoder::open(&clip.track)?;
    let total = clip.video.len() as u32;
    let mut written = 0u32;
    let mut filled = 0u32;
    let mut truncated = false;
    let mut planes = Planes::default();
    let mut held: Option<Frame> = None;

    let mut take = |next: Option<Frame>| -> Result<bool> {
        let slots = match &next {
            Some(frame) => pacer.slots(shown_at(frame)),
            None => 1,
        };
        if slots == 0 {
            return Ok(true);
        }
        if filled >= budget {
            return Ok(false);
        }
        if let Some(previous) = std::mem::replace(&mut held, next) {
            let slots = slots.min(budget - filled);
            let shown_for = (delay as u32 * slots).min(u16::MAX as u32) as u16;
            write_frame(&mut encoder, &previous, width, height, shown_for, &mut planes)?;
            filled += slots;
            written += 1;
        }
        Ok(true)
    };

    'outer: for (index, packet) in clip.video.iter().enumerate() {
        for frame in decoder.push(packet)? {
            if !take(Some(frame))? {
                truncated = true;
                break 'outer;
            }
        }
        progress(index as u32 + 1, total)?;
    }

    if !truncated {
        for frame in decoder.finish()? {
            if !take(Some(frame))? {
                truncated = true;
                break;
            }
        }
    }
    if !truncated && !take(None)? {
        truncated = true;
    }
    progress(total, total)?;

    if written == 0 {
        bail!("the clip produced no frames to turn into a GIF");
    }

    drop(encoder);
    writer
        .into_inner()
        .map_err(|e| anyhow::anyhow!("{}", e.error()))
        .with_context(|| format!("could not finish writing {}", destination.display()))?;

    Ok((written, filled, truncated))
}

pub struct Pacer {
    interval: i64,
    next_due: Option<i64>,
}

impl Pacer {
    pub fn new(delay_centiseconds: u16) -> Self {
        Self {
            interval: (TIME_BASE_DEN as i64 * delay_centiseconds as i64 / 100).max(1),
            next_due: None,
        }
    }

    pub fn slots(&mut self, pts: i64) -> u32 {
        if pts == ff::AV_NOPTS_VALUE {
            return 0;
        }
        let due = *self.next_due.get_or_insert(pts);
        if pts < due {
            return 0;
        }
        let slots = (pts - due) / self.interval + 1;
        self.next_due = Some(due.saturating_add(slots.saturating_mul(self.interval)));
        slots.min(u32::MAX as i64) as u32
    }
}

#[derive(Default)]
pub struct Planes {
    pub luma: Vec<u8>,
    pub blue: Vec<u8>,
    pub red: Vec<u8>,
    pub rgb: Vec<u8>,
}

fn write_frame<W: std::io::Write>(
    encoder: &mut gif::Encoder<W>,
    frame: &Frame,
    width: u32,
    height: u32,
    delay: u16,
    planes: &mut Planes,
) -> Result<()> {
    let full_range = planar_420(frame, "GIF export")?;
    read_planes(frame, width, height, planes)?;
    to_rgb(planes, full_range);

    let mut out = gif::Frame::from_rgb_speed(
        width as u16,
        height as u16,
        &planes.rgb,
        QUANTISE_SPEED,
    );
    out.delay = delay;
    encoder
        .write_frame(&out)
        .context("could not write a GIF frame")?;
    Ok(())
}

fn read_planes(frame: &Frame, width: u32, height: u32, planes: &mut Planes) -> Result<()> {
    let raw = frame.0;
    let (source_width, source_height) = unsafe { ((*raw).width, (*raw).height) };

    if source_width <= 0 || source_height <= 0 {
        bail!("the decoder returned a {source_width}x{source_height} frame");
    }

    let (source_width, source_height) = (source_width as usize, source_height as usize);
    let chroma_width = source_width.div_ceil(2);
    let chroma_height = source_height.div_ceil(2);

    unsafe {
        box_scale(
            (*raw).data[0],
            (*raw).linesize[0] as usize,
            source_width,
            source_height,
            width as usize,
            height as usize,
            &mut planes.luma,
        )?;
        box_scale(
            (*raw).data[1],
            (*raw).linesize[1] as usize,
            chroma_width,
            chroma_height,
            width as usize,
            height as usize,
            &mut planes.blue,
        )?;
        box_scale(
            (*raw).data[2],
            (*raw).linesize[2] as usize,
            chroma_width,
            chroma_height,
            width as usize,
            height as usize,
            &mut planes.red,
        )?;
    }
    Ok(())
}

pub unsafe fn box_scale(
    data: *const u8,
    stride: usize,
    source_width: usize,
    source_height: usize,
    width: usize,
    height: usize,
    out: &mut Vec<u8>,
) -> Result<()> {
    if data.is_null() {
        bail!("the decoder handed back a frame with a missing plane");
    }
    if stride < source_width {
        bail!("a {source_width} wide plane cannot have a stride of {stride}");
    }

    out.clear();
    out.reserve(width * height);

    for y in 0..height {
        let top = y * source_height / height;
        let bottom = (((y + 1) * source_height).div_ceil(height)).max(top + 1);
        for x in 0..width {
            let left = x * source_width / width;
            let right = (((x + 1) * source_width).div_ceil(width)).max(left + 1);

            let mut sum = 0u32;
            for row in top..bottom {
                let base = data.add(row * stride);
                for column in left..right {
                    sum += *base.add(column) as u32;
                }
            }
            let count = ((bottom - top) * (right - left)) as u32;
            out.push((sum / count) as u8);
        }
    }
    Ok(())
}

pub fn to_rgb(planes: &mut Planes, full_range: bool) {
    let pixels = planes.luma.len();
    planes.rgb.clear();
    planes.rgb.reserve(pixels * 3);

    for index in 0..pixels {
        let blue = planes.blue[index] as f32 - 128.0;
        let red = planes.red[index] as f32 - 128.0;
        let luma = if full_range {
            planes.luma[index] as f32
        } else {
            (planes.luma[index] as f32 - 16.0) * 1.164_383
        };

        let (r, g, b) = if full_range {
            (
                luma + 1.5748 * red,
                luma - 0.1873 * blue - 0.4681 * red,
                luma + 1.8556 * blue,
            )
        } else {
            (
                luma + 1.792_741 * red,
                luma - 0.213_249 * blue - 0.532_909 * red,
                luma + 2.112_402 * blue,
            )
        };

        planes.rgb.push(clamp(r));
        planes.rgb.push(clamp(g));
        planes.rgb.push(clamp(b));
    }
}

fn clamp(value: f32) -> u8 {
    value.round().clamp(0.0, 255.0) as u8
}
