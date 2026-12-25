use anyhow::{bail, Result};

use crate::codec::Frame;
use crate::overlay::{blur, Channel, Plane, Rect};
use crate::render::Ratio;
use crate::scale::Scaler;

const SHRINK: usize = 8;
const SOFTNESS: f32 = 0.03;

pub struct Layout {
    pub width: u32,
    pub height: u32,
    pub inner: Rect,
    pub cover: Rect,
}

pub fn layout(source_width: u32, source_height: u32, ratio: Ratio) -> Option<Layout> {
    let (across, down) = ratio;
    if source_width < 2 || source_height < 2 || across <= 0 || down <= 0 {
        return None;
    }
    let short = i64::from(source_width.min(source_height));
    let (width, height) = if across >= down {
        (short * across / down, short)
    } else {
        (short, short * down / across)
    };
    let (width, height) = ((width & !1) as usize, (height & !1) as usize);
    let source = (source_width as usize, source_height as usize);
    if width == 0 || height == 0 {
        return None;
    }

    let wide = source.0 * height >= source.1 * width;
    let inner = if wide {
        let tall = (width * source.1 / source.0) & !1;
        centred(width, tall, width, height)
    } else {
        let across = (height * source.0 / source.1) & !1;
        centred(across, height, width, height)
    };
    let cover = if wide {
        let across = (source.1 * width / height).max(1);
        centred(across, source.1, source.0, source.1)
    } else {
        let tall = (source.0 * height / width).max(1);
        centred(source.0, tall, source.0, source.1)
    };
    if inner.width == 0 || inner.height == 0 {
        return None;
    }
    Some(Layout { width: width as u32, height: height as u32, inner, cover })
}

fn centred(width: usize, height: usize, room_width: usize, room_height: usize) -> Rect {
    Rect {
        left: (room_width.saturating_sub(width) / 2) & !1,
        top: (room_height.saturating_sub(height) / 2) & !1,
        width: width.min(room_width),
        height: height.min(room_height),
    }
}

struct Lane {
    channel: Channel,
    small: (usize, usize),
    cover: Rect,
    inner: Rect,
    shrink: Scaler,
    grow: Scaler,
    fit: Scaler,
    shrunk: Vec<u8>,
}

pub struct Backdrop {
    pub width: u32,
    pub height: u32,
    softness: u32,
    lanes: [Lane; 3],
}

impl Backdrop {
    pub fn new(source_width: u32, source_height: u32, ratio: Ratio) -> Result<Self> {
        let Some(plan) = layout(source_width, source_height, ratio) else {
            bail!("a {source_width}x{source_height} clip does not fit into {}:{}", ratio.0, ratio.1);
        };
        let lane = |channel: Channel| {
            let half = if channel == Channel::Luma { 1 } else { 2 };
            let source = (
                (source_width as usize).div_ceil(half),
                (source_height as usize).div_ceil(half),
            );
            let part = |rect: Rect| Rect {
                left: rect.left / half,
                top: rect.top / half,
                width: (rect.width / half).max(1),
                height: (rect.height / half).max(1),
            };
            let (cover, inner) = (part(plan.cover), part(plan.inner));
            let full = (plan.width as usize / half, plan.height as usize / half);
            let small = ((full.0 / SHRINK).max(1), (full.1 / SHRINK).max(1));
            Lane {
                channel,
                small,
                cover,
                inner,
                shrink: Scaler::new((cover.width, cover.height), small),
                grow: Scaler::new(small, full),
                fit: Scaler::new(source, (inner.width, inner.height)),
                shrunk: vec![0; small.0 * small.1],
            }
        };
        let shortest = plan.width.min(plan.height) as f32 / SHRINK as f32;
        Ok(Self {
            width: plan.width,
            height: plan.height,
            softness: ((shortest * SOFTNESS).round() as u32).max(2),
            lanes: [lane(Channel::Luma), lane(Channel::Blue), lane(Channel::Red)],
        })
    }

    pub(crate) fn apply(&mut self, frame: &Frame) -> Result<Frame> {
        let made = Frame::blank_like(frame, self.width, self.height)?;
        for (index, lane) in self.lanes.iter_mut().enumerate() {
            let half = if index == 0 { 1 } else { 2 };
            let (source, source_stride, into, into_stride) = unsafe {
                let source_width = ((*frame.0).width.max(0) as usize).div_ceil(half);
                let source_height = ((*frame.0).height.max(0) as usize).div_ceil(half);
                let source_stride = (*frame.0).linesize[index].max(0) as usize;
                let into_stride = (*made.0).linesize[index].max(0) as usize;
                if (*frame.0).data[index].is_null() || source_stride < source_width {
                    bail!("the decoder handed back a frame with a missing plane");
                }
                (
                    std::slice::from_raw_parts((*frame.0).data[index], source_stride * source_height),
                    source_stride,
                    std::slice::from_raw_parts_mut(
                        (*made.0).data[index],
                        into_stride * (self.height as usize / half),
                    ),
                    into_stride,
                )
            };
            lane.draw(source, source_stride, into, into_stride, self.softness);
        }
        Ok(made)
    }
}

impl Lane {
    fn draw(
        &mut self,
        source: &[u8],
        source_stride: usize,
        into: &mut [u8],
        into_stride: usize,
        softness: u32,
    ) {
        let cover = &source[self.cover.top * source_stride + self.cover.left..];
        let rows = self.cover.height * source_stride;
        self.shrink.run(&cover[..rows.min(cover.len())], source_stride, &mut self.shrunk, self.small.0);
        let whole = Rect { left: 0, top: 0, width: self.small.0, height: self.small.1 };
        let mut plane = Plane {
            data: &mut self.shrunk,
            stride: self.small.0,
            width: self.small.0,
            height: self.small.1,
            channel: self.channel,
        };
        blur(&mut plane, whole, softness);
        self.grow.run(&self.shrunk, self.small.0, into, into_stride);
        self.fit.run(
            source,
            source_stride,
            &mut into[self.inner.top * into_stride + self.inner.left..],
            into_stride,
        );
    }
}
