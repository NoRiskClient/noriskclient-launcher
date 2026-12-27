use anyhow::{bail, Result};
use norisk_ipc::{ExportVerticalRequest, TransitionKind};

use crate::av::TIME_BASE_DEN;
use crate::codec::{planar_420, shown_at, Decoder, Frame};
use crate::look::{cover, planes, Tint};
use crate::pace::Pace;
use crate::trim::SourceClip;
use crate::zoom::Window;

pub const LONGEST_SECONDS: f64 = 2.0;
const SHORTEST_HALF_SECONDS: f64 = 0.05;
const RUSH: f64 = 1.5;
const ONE: i32 = 1 << 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Before,
    After,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Join {
    pub kind: TransitionKind,
    pub from: i64,
    pub to: i64,
    pub shown: i64,
    pub half: i64,
    pub rate_before: f64,
    pub rate_after: f64,
}

pub fn needs_both(kind: TransitionKind) -> bool {
    matches!(kind, TransitionKind::Crossfade | TransitionKind::Slide | TransitionKind::Zoom)
}

impl Join {
    pub fn along(&self, shown: i64) -> Option<f64> {
        let along = (shown - self.shown) as f64 / self.half as f64;
        (-1.0..1.0).contains(&along).then_some(along)
    }

    pub fn partner(&self, shown: i64) -> (Side, i64) {
        let apart = (shown - self.shown) as f64;
        if apart < 0.0 {
            (Side::After, self.to + (apart * self.rate_after) as i64)
        } else {
            (Side::Before, self.from + (apart * self.rate_before) as i64)
        }
    }

    pub fn edge(&self, side: Side) -> i64 {
        match side {
            Side::Before => self.from - 1,
            Side::After => self.to,
        }
    }

    pub fn loudness(&self, side: Side, shown: i64) -> f32 {
        let along = (shown - self.shown) as f64 / self.half as f64;
        let turn = (along.clamp(-1.0, 1.0) + 1.0) * std::f64::consts::FRAC_PI_4;
        let level = match (self.kind, side) {
            (TransitionKind::Flash, _) => 1.0,
            (TransitionKind::Black, Side::Before) => -along,
            (TransitionKind::Black, Side::After) => along,
            (_, Side::Before) => turn.cos(),
            (_, Side::After) => turn.sin(),
        };
        level.clamp(0.0, 1.0) as f32
    }

    pub fn window(&self, side: Side, along: f64, centre: (f64, f64)) -> Option<Window> {
        if self.kind != TransitionKind::Zoom {
            return None;
        }
        let near = match side {
            Side::Before => (along + 1.0) / 2.0,
            Side::After => (1.0 - along) / 2.0,
        };
        let size = 1.0 / (1.0 + RUSH * near * near);
        Some(Window { left: centre.0 * (1.0 - size), top: centre.1 * (1.0 - size), size })
    }
}

pub fn joins(request: &ExportVerticalRequest, pace: &Pace, origin: i64, start: i64, end: i64) -> Vec<Join> {
    let second = f64::from(TIME_BASE_DEN);
    let kept = pace.gaps.kept(start, end);
    let shown = |(from, to): (i64, i64)| (pace.squeeze(to) - pace.squeeze(from)) as f64;
    kept.windows(2)
        .filter_map(|pair| {
            let (from, to) = (pair[0].1, pair[1].0);
            let wanted = request.transitions.iter().find(|one| {
                one.at_seconds.is_finite() && one.seconds.is_finite() && one.seconds > 0.0 && {
                    let at = norisk_ipc::ticks_at(origin, one.at_seconds, i64::from(TIME_BASE_DEN));
                    (from..=to).contains(&at)
                }
            })?;
            let (rate_before, rate_after) = (pace.rate_at(from - 1), pace.rate_at(to));
            let mut half = (wanted.seconds.min(LONGEST_SECONDS) * second / 2.0)
                .min(shown(pair[0]) / 2.0)
                .min(shown(pair[1]) / 2.0);
            if needs_both(wanted.kind) {
                half = half.min((to - from) as f64 / rate_before.max(rate_after));
            }
            (half >= SHORTEST_HALF_SECONDS * second).then(|| Join {
                kind: wanted.kind,
                from,
                to,
                shown: pace.squeeze(to),
                half: half as i64,
                rate_before,
                rate_after,
            })
        })
        .collect()
}

pub fn smooth(along: f64) -> f64 {
    let along = along.clamp(0.0, 1.0);
    along * along * (3.0 - 2.0 * along)
}

pub fn mix(into: &mut [u8], other: &[u8], share: f64) {
    let share = (share.clamp(0.0, 1.0) * f64::from(ONE)).round() as i32;
    for (value, other) in into.iter_mut().zip(other) {
        *value = ((i32::from(*value) * (ONE - share) + i32::from(*other) * share + ONE / 2) / ONE) as u8;
    }
}

pub fn slide(before: &mut [u8], after: &[u8], (left, width): (usize, usize), moved: usize) {
    let left = left.min(before.len());
    let width = width.min(before.len() - left);
    let moved = moved.min(width);
    let seam = left + width - moved;
    before.copy_within(moved..moved + seam, 0);
    let rest = before.len() - seam;
    before[seam..].copy_from_slice(&after[left..left + rest]);
}

pub struct Visible {
    pub left: f64,
    pub width: f64,
}

pub(crate) fn blended(
    join: &Join,
    along: f64,
    before: Frame,
    after: Frame,
    visible: &Visible,
) -> Result<Frame> {
    let share = (along + 1.0) / 2.0;
    planes(&before, |index, plane, stride, width, _| {
        let half = if index == 0 { 1 } else { 2 };
        let (other, other_stride) = unsafe {
            let stride = (*after.0).linesize[index].max(0) as usize;
            let height = ((*after.0).height.max(0) as usize).div_ceil(half);
            if (*after.0).data[index].is_null() || stride < width {
                bail!("the decoder handed back a frame with a missing plane");
            }
            (std::slice::from_raw_parts((*after.0).data[index], stride * height), stride)
        };
        let whole = width * half;
        let part = |share: f64| (share * whole as f64 / 2.0).round() as usize * 2 / half;
        let room = (part(visible.left), part(visible.width));
        let moved = part(visible.width * smooth(share));
        for (row, other) in plane.chunks_mut(stride).zip(other.chunks(other_stride)) {
            let (row, other) = (&mut row[..width], &other[..width]);
            match join.kind {
                TransitionKind::Slide => slide(row, other, room, moved),
                TransitionKind::Zoom => mix(row, other, smooth(along + 0.5)),
                _ => mix(row, other, share),
            }
        }
        Ok(())
    })?;
    Ok(before)
}

pub(crate) fn covered(join: &Join, along: f64, frame: &Frame) -> Result<()> {
    let near = 1.0 - along.abs();
    match join.kind {
        TransitionKind::Black => cover(frame, Tint::BLACK, near),
        _ => cover(frame, Tint::WHITE, near * near),
    }
}

struct Reel {
    side: (i64, Side),
    decoder: Decoder,
    next: usize,
    waiting: std::collections::VecDeque<Frame>,
    current: Option<Frame>,
    drained: bool,
}

pub(crate) struct Partner<'a> {
    clip: &'a SourceClip,
    slack: i64,
    reel: Option<Reel>,
}

impl<'a> Partner<'a> {
    pub(crate) fn new(clip: &'a SourceClip) -> Self {
        let slack = i64::from(TIME_BASE_DEN) / i64::from(clip.track.fps.max(1)) / 2;
        Self { clip, slack, reel: None }
    }

    pub(crate) fn frame(&mut self, join: &Join, side: Side, wanted: i64) -> Result<Frame> {
        let packets = &self.clip.video;
        if self.reel.as_ref().is_none_or(|reel| reel.side != (join.from, side)) {
            self.reel = Some(Reel {
                side: (join.from, side),
                decoder: Decoder::open(&self.clip.track)?,
                next: crate::trim::keyframe_index_at_or_before(packets, wanted).unwrap_or(0),
                waiting: Default::default(),
                current: None,
                drained: false,
            });
        }
        let Some(reel) = &mut self.reel else {
            bail!("no second picture for the transition");
        };
        loop {
            while let Some(frame) = reel.waiting.front() {
                if reel.current.is_some() && shown_at(frame) > wanted + self.slack {
                    break;
                }
                reel.current = reel.waiting.pop_front();
            }
            if !reel.waiting.is_empty() || reel.drained {
                break;
            }
            match packets.get(reel.next) {
                Some(packet) => reel.waiting.extend(reel.decoder.push(packet)?),
                None => {
                    reel.waiting.extend(reel.decoder.finish()?);
                    reel.drained = true;
                }
            }
            reel.next += 1;
        }
        let Some(frame) = &reel.current else {
            bail!("the clip has no second picture for the transition");
        };
        planar_420(frame, "rendering")?;
        frame.share()
    }
}
