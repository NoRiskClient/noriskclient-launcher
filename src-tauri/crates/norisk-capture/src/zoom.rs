use anyhow::{bail, Result};
use norisk_ipc::ZoomSpan;

use crate::codec::Frame;
use crate::scale::Scaler;

pub const STRONGEST: f64 = 4.0;
const EASE_SECONDS: f64 = 0.3;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Window {
    pub left: f64,
    pub top: f64,
    pub size: f64,
}

pub fn window(zooms: &[ZoomSpan], seconds: f64) -> Option<Window> {
    let zoom = zooms
        .iter()
        .find(|zoom| seconds >= zoom.start_seconds && seconds < zoom.end_seconds)?;
    let ease = EASE_SECONDS.min((zoom.end_seconds - zoom.start_seconds) / 2.0);
    let along = (seconds - zoom.start_seconds).min(zoom.end_seconds - seconds);
    let along = (along / ease).clamp(0.0, 1.0);
    let eased = along * along * (3.0 - 2.0 * along);
    let factor = if zoom.factor.is_finite() { zoom.factor.clamp(1.0, STRONGEST) } else { 1.0 };
    let size = 1.0 / (1.0 + (factor - 1.0) * eased);
    let place = |focus: f64| {
        let focus = if focus.is_finite() { focus.clamp(0.0, 1.0) } else { 0.5 };
        focus * (1.0 - size)
    };
    (size < 1.0).then(|| Window { left: place(zoom.focus_x), top: place(zoom.focus_y), size })
}

pub struct Zoomer {
    zooms: Vec<ZoomSpan>,
    ready: Option<(Window, (i32, i32), [Scaler; 3])>,
}

impl Window {
    pub fn within(self, outer: Option<Window>) -> Window {
        outer.map_or(self, |outer| Window {
            left: outer.left + outer.size * self.left,
            top: outer.top + outer.size * self.top,
            size: outer.size * self.size,
        })
    }
}

impl Zoomer {
    pub fn new(zooms: &[ZoomSpan]) -> Self {
        Self { zooms: zooms.to_vec(), ready: None }
    }

    pub(crate) fn window(&self, seconds: f64) -> Option<Window> {
        window(&self.zooms, seconds)
    }

    pub(crate) fn show(&mut self, frame: Frame, window: Option<Window>) -> Result<Frame> {
        let Some(window) = window else {
            return Ok(frame);
        };
        let (width, height) = unsafe { ((*frame.0).width, (*frame.0).height) };
        if width <= 0 || height <= 0 {
            bail!("the decoder returned a {width}x{height} frame");
        }
        if !matches!(&self.ready, Some((made, size, _)) if *made == window && *size == (width, height)) {
            let scaler = |half: usize| {
                let plane = ((width as usize).div_ceil(half), (height as usize).div_ceil(half));
                let across = |share: f64| share * f64::from(width) / half as f64;
                let down = |share: f64| share * f64::from(height) / half as f64;
                Scaler::window(
                    plane,
                    plane,
                    (across(window.left), down(window.top)),
                    (across(window.size), down(window.size)),
                )
            };
            self.ready = Some((window, (width, height), [scaler(1), scaler(2), scaler(2)]));
        }
        let Some((_, _, scalers)) = &mut self.ready else {
            return Ok(frame);
        };

        let made = Frame::blank_like(&frame, width as u32, height as u32)?;
        for (index, scaler) in scalers.iter_mut().enumerate() {
            let half = if index == 0 { 1 } else { 2 };
            let (plane_width, plane_height) =
                ((width as usize).div_ceil(half), (height as usize).div_ceil(half));
            unsafe {
                let from_stride = (*frame.0).linesize[index].max(0) as usize;
                let into_stride = (*made.0).linesize[index].max(0) as usize;
                if (*frame.0).data[index].is_null() || from_stride < plane_width {
                    bail!("the decoder handed back a frame with a missing plane");
                }
                scaler.run(
                    std::slice::from_raw_parts((*frame.0).data[index], from_stride * plane_height),
                    from_stride,
                    std::slice::from_raw_parts_mut((*made.0).data[index], into_stride * plane_height),
                    into_stride,
                );
            }
        }
        Ok(made)
    }
}
