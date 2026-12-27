use anyhow::{bail, Result};
use ffmpeg_next::ffi as ff;

use crate::av::{av_error, TIME_BASE_DEN};
use crate::codec::Frame;

pub const LONGEST_FADE_SECONDS: f64 = 3.0;

const BLACK_LUMA: u8 = 16;
const BLACK_CHROMA: u8 = 128;
const ONE: i32 = 1 << 8;

#[derive(Debug, Clone, Copy)]
pub struct Fades {
    opening: f64,
    closing: f64,
    length: f64,
}

impl Fades {
    pub fn new(request: &norisk_ipc::ExportVerticalRequest, length_ticks: i64) -> Self {
        let usable = |seconds: f64| {
            if seconds.is_finite() {
                seconds.clamp(0.0, LONGEST_FADE_SECONDS)
            } else {
                0.0
            }
        };
        let length = length_ticks.max(0) as f64 / TIME_BASE_DEN as f64;
        let (opening, closing) = (usable(request.fade_in_seconds), usable(request.fade_out_seconds));
        let shrink = if opening + closing > length { length / (opening + closing) } else { 1.0 };
        Self { opening: opening * shrink, closing: closing * shrink, length }
    }

    pub fn any(&self) -> bool {
        self.opening > 0.0 || self.closing > 0.0
    }

    pub fn level(&self, seconds: f64) -> f32 {
        let part = |along: f64, fade: f64| if fade > 0.0 { (along / fade).clamp(0.0, 1.0) } else { 1.0 };
        part(seconds, self.opening).min(part(self.length - seconds, self.closing)) as f32
    }

    pub(crate) fn dim(&self, frame: &Frame, shown_ticks: i64) -> Result<()> {
        let level = self.level(shown_ticks as f64 / TIME_BASE_DEN as f64);
        if level >= 1.0 {
            return Ok(());
        }
        unsafe {
            let rc = ff::av_frame_make_writable(frame.0);
            if rc < 0 {
                bail!("could not make a frame writable to fade it: {}", av_error(rc));
            }
            for index in 0..3 {
                let half = if index == 0 { 1 } else { 2 };
                let width = ((*frame.0).width.max(0) as usize).div_ceil(half);
                let height = ((*frame.0).height.max(0) as usize).div_ceil(half);
                let stride = (*frame.0).linesize[index].max(0) as usize;
                if (*frame.0).data[index].is_null() || stride < width {
                    bail!("the decoder handed back a frame with a missing plane");
                }
                let plane = std::slice::from_raw_parts_mut((*frame.0).data[index], stride * height);
                let black = if index == 0 { BLACK_LUMA } else { BLACK_CHROMA };
                for row in plane.chunks_mut(stride) {
                    sink(&mut row[..width], black, level);
                }
            }
        }
        Ok(())
    }
}

pub fn sink(row: &mut [u8], black: u8, level: f32) {
    let keep = (level * ONE as f32).round() as i32;
    let black = i32::from(black);
    for value in row {
        *value = (black + ((i32::from(*value) - black) * keep + ONE / 2) / ONE).clamp(0, 255) as u8;
    }
}
