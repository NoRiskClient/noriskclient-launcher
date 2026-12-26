use anyhow::{bail, Result};
use ffmpeg_next::ffi as ff;
use norisk_ipc::{EffectKind, EffectSpan};

use crate::av::av_error;
use crate::codec::Frame;
use crate::overlay::to_yuv;
use crate::zoom::Window;

const EASE_SECONDS: f64 = 0.2;
const SHAKE_REACH: f64 = 0.035;
const FILM_STEPS: f64 = 12.0;
const GLITCH_STEPS: f64 = 10.0;
const VIGNETTE_FROM: f32 = 0.45;
const REFERENCE_HEIGHT: usize = 1080;
const ONE: i32 = 1 << 8;

pub const GRAIN_SIDE: usize = 128;
const GRAIN_CELL: usize = 3;

pub fn chance(step: u32, salt: u32) -> f64 {
    let mixed = step.wrapping_mul(374_761_393).wrapping_add(salt.wrapping_mul(668_265_263));
    let mixed = (mixed ^ (mixed >> 13)).wrapping_mul(1_274_126_177);
    f64::from(mixed ^ (mixed >> 16)) / 4_294_967_296.0
}

fn step_at(seconds: f64, rate: f64) -> u32 {
    (seconds.max(0.0) * rate + 1e-6) as u32
}

pub fn level(effect: &EffectSpan, seconds: f64) -> f64 {
    let length = effect.end_seconds - effect.start_seconds;
    if !effect.strength.is_finite() || !(seconds >= effect.start_seconds && seconds < effect.end_seconds) {
        return 0.0;
    }
    let strength = effect.strength.clamp(0.0, 1.0);
    if effect.kind == EffectKind::Flash {
        let left = 1.0 - (seconds - effect.start_seconds) / length;
        return strength * left * left;
    }
    let ease = EASE_SECONDS.min(length / 2.0);
    let along = (seconds - effect.start_seconds).min(effect.end_seconds - seconds);
    strength * crate::join::smooth(along / ease)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tint {
    luma: f32,
    blue: f32,
    red: f32,
}

impl Tint {
    pub const BLACK: Tint = Tint { luma: 16.0, blue: 128.0, red: 128.0 };
    pub const WHITE: Tint = Tint { luma: 235.0, blue: 128.0, red: 128.0 };

    fn of(colour: u32) -> Self {
        let (luma, blue, red) = to_yuv(colour);
        Self { luma: f32::from(luma), blue: f32::from(blue), red: f32::from(red) }
    }

    fn channel(&self, index: usize) -> f32 {
        [self.luma, self.blue, self.red][index]
    }
}

const WARM: u32 = 0xff8c28;
const COLD: u32 = 0x2878ff;
const SEPIA: u32 = 0xbe8c46;
const GREY: f32 = 125.5;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tone {
    pub colour: f32,
    pub contrast: f32,
    tints: [(Tint, f32); 4],
}

impl Tone {
    pub fn map(&self, index: usize, value: u8) -> u8 {
        let value = f32::from(value);
        let (centre, gain, top) = if index == 0 {
            (GREY, self.contrast, 235.0)
        } else {
            (128.0, self.contrast * self.colour, 240.0)
        };
        let mut value = ((value - centre) * gain + centre).clamp(16.0, top);
        for (tint, share) in &self.tints {
            value += (tint.channel(index) - value) * share;
        }
        value.round() as u8
    }
}

pub fn tone(effects: &[EffectSpan], seconds: f64) -> Option<Tone> {
    let none = (Tint::BLACK, 0.0);
    let plain = Tone { colour: 1.0, contrast: 1.0, tints: [none; 4] };
    let mut tone = plain;
    for effect in effects {
        let level = level(effect, seconds) as f32;
        if level <= 0.0 {
            continue;
        }
        match effect.kind {
            EffectKind::Mono => tone.colour *= 1.0 - level,
            EffectKind::Vivid => {
                tone.colour *= 1.0 + 0.9 * level;
                tone.contrast *= 1.0 + 0.18 * level;
            }
            EffectKind::Warm => {
                tone.contrast *= 1.0 + 0.1 * level;
                tone.tints[0] = (Tint::of(WARM), 0.24 * level);
            }
            EffectKind::Cold => {
                tone.contrast *= 1.0 + 0.1 * level;
                tone.tints[1] = (Tint::of(COLD), 0.24 * level);
            }
            EffectKind::Film => {
                let flicker = chance(step_at(seconds, FILM_STEPS), 5) as f32;
                tone.colour *= 1.0 - 0.8 * level;
                tone.contrast *= 1.0 + 0.1 * level;
                tone.tints[2] = (Tint::of(SEPIA), 0.28 * level);
                tone.tints[3] = (Tint::BLACK, 0.14 * level * flicker);
            }
            EffectKind::Shake | EffectKind::Flash | EffectKind::Vignette | EffectKind::Glitch => {}
        }
    }
    (tone != plain).then_some(tone)
}

pub fn shake(effects: &[EffectSpan], seconds: f64) -> Option<Window> {
    let level = strongest(effects, EffectKind::Shake, seconds);
    let reach = SHAKE_REACH * level;
    let wave = |speed: f64, start: f64| (std::f64::consts::TAU * speed * seconds + start).sin();
    let (across, down) = (
        0.6 * wave(7.3, 0.0) + 0.4 * wave(11.7, 1.3),
        0.6 * wave(8.9, 2.1) + 0.4 * wave(12.7, 0.4),
    );
    (level > 0.0).then(|| Window {
        left: reach * (1.0 + across),
        top: reach * (1.0 + down),
        size: 1.0 - 2.0 * reach,
    })
}

fn strongest(effects: &[EffectSpan], kind: EffectKind, seconds: f64) -> f64 {
    effects
        .iter()
        .filter(|effect| effect.kind == kind)
        .map(|effect| level(effect, seconds))
        .fold(0.0, f64::max)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Band {
    pub top: f64,
    pub height: f64,
    pub shift: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Tear {
    pub split: f64,
    pub bands: Vec<Band>,
}

pub fn tear(effects: &[EffectSpan], seconds: f64) -> Option<Tear> {
    let level = strongest(effects, EffectKind::Glitch, seconds);
    if level <= 0.0 {
        return None;
    }
    let step = step_at(seconds, GLITCH_STEPS);
    let quiet = chance(step, 9) < 0.3;
    let size = 0.012 * level * if quiet { 0.3 } else { 0.4 + 0.6 * chance(step, 1) };
    let split = if chance(step, 2) < 0.5 { -size } else { size };
    let bands = (0..if quiet { 0 } else { 4 })
        .map(|band| Band {
            top: 0.9 * chance(step, 10 + band * 3),
            height: 0.02 + 0.08 * chance(step, 11 + band * 3),
            shift: 0.16 * level * (chance(step, 12 + band * 3) - 0.5),
        })
        .collect();
    Some(Tear { split, bands })
}

pub fn grain() -> Vec<i8> {
    (0..(GRAIN_SIDE * GRAIN_SIDE) as u32)
        .map(|cell| (chance(cell, 77) * 255.0 - 127.0).floor() as i8)
        .collect()
}

pub fn torn(row: &[u8], into: &mut [u8], shift: isize) {
    let shift = shift.rem_euclid(row.len().max(1) as isize) as usize;
    into[shift..].copy_from_slice(&row[..row.len() - shift]);
    into[..shift].copy_from_slice(&row[row.len() - shift..]);
}

const BLUE_SPAN: f32 = 1.8556 * 219.0 / 224.0;
const RED_SPAN: f32 = 1.5748 * 219.0 / 224.0;

pub struct Rows<'a> {
    pub luma: [&'a [u8]; 2],
    pub blue: &'a [u8],
    pub red: &'a [u8],
}

pub fn split(rows: &Rows, luma: [&mut [u8]; 2], blue: &mut [u8], red: &mut [u8], shift: isize) {
    let width = rows.luma[0].len();
    let turned = |row: &[u8], by: isize| {
        let mut into = vec![0u8; row.len()];
        torn(row, &mut into, by);
        into
    };
    let wide = |row: &[u8]| -> Vec<u8> { (0..width).map(|at| row[at / 2]).collect() };
    let difference = |value: u8, span: f32| span * (f32::from(value) - 128.0);
    let (wide_blue, wide_red) = (wide(rows.blue), wide(rows.red));
    let (cool_chroma, warm_chroma) = (turned(&wide_blue, -shift), turned(&wide_red, shift));

    let mut sums = vec![(0f32, 0f32); width];
    let mut lines = 0f32;
    for (from, into) in rows.luma.iter().zip(luma) {
        if into.is_empty() {
            continue;
        }
        lines += 1.0;
        let (warm_luma, cool_luma) = (turned(from, shift), turned(from, -shift));
        let light = from.iter().zip(&warm_luma).zip(&cool_luma);
        let chroma = wide_blue.iter().zip(&wide_red).zip(&cool_chroma).zip(&warm_chroma);
        for (((into, sum), ((here, left), right)), (((blue, red), cool), warm)) in
            into.iter_mut().zip(&mut sums).zip(light).zip(chroma)
        {
            let green = f32::from(*here) - 16.0
                - difference(*blue, 0.1873 / 1.8556 * BLUE_SPAN)
                - difference(*red, 0.4681 / 1.5748 * RED_SPAN);
            let warm = (f32::from(*left) - 16.0 + difference(*warm, RED_SPAN)).clamp(0.0, 219.0);
            let cool = (f32::from(*right) - 16.0 + difference(*cool, BLUE_SPAN)).clamp(0.0, 219.0);
            let made = 0.2126 * warm + 0.7152 * green.clamp(0.0, 219.0) + 0.0722 * cool;
            *into = (made + 16.5) as u8;
            sum.0 += cool - made;
            sum.1 += warm - made;
        }
    }
    for ((pair, blue), red) in sums.chunks(2).zip(blue).zip(red) {
        let count = lines.max(1.0) * pair.len() as f32;
        let (cool, warm) = pair.iter().fold((0.0, 0.0), |sum, one| (sum.0 + one.0, sum.1 + one.1));
        *blue = (128.5 + cool / count / BLUE_SPAN).clamp(16.0, 240.0) as u8;
        *red = (128.5 + warm / count / RED_SPAN).clamp(16.0, 240.0) as u8;
    }
}

pub fn shades(width: usize, height: usize, visible: Visible) -> Vec<u8> {
    let (left, top, across, down) = visible;
    let place = |at: usize, count: usize, from: f64, size: f64| {
        (((at as f64 + 0.5) / count as f64 - from) / size - 0.5) * 2.0
    };
    let squares = |count: usize, from: f64, size: f64| -> Vec<f32> {
        (0..count).map(|at| (place(at, count, from, size).powi(2) / 2.0) as f32).collect()
    };
    let columns = squares(width, left, across);
    let gain = 255.0 / (1.0 - VIGNETTE_FROM);
    squares(height, top, down)
        .into_iter()
        .flat_map(|row| {
            columns
                .iter()
                .map(move |column| (((row + column).sqrt() - VIGNETTE_FROM) * gain).clamp(0.0, 255.0) as u8)
        })
        .collect()
}

pub(crate) fn planes(
    frame: &Frame,
    mut change: impl FnMut(usize, &mut [u8], usize, usize, usize) -> Result<()>,
) -> Result<()> {
    unsafe {
        let rc = ff::av_frame_make_writable(frame.0);
        if rc < 0 {
            bail!("could not make a frame writable for an effect: {}", av_error(rc));
        }
        for index in 0..3 {
            let half = if index == 0 { 1 } else { 2 };
            let width = ((*frame.0).width.max(0) as usize).div_ceil(half);
            let height = ((*frame.0).height.max(0) as usize).div_ceil(half);
            let stride = (*frame.0).linesize[index].max(0) as usize;
            if (*frame.0).data[index].is_null() || stride < width || width == 0 {
                bail!("the decoder handed back a frame with a missing plane");
            }
            let plane = std::slice::from_raw_parts_mut((*frame.0).data[index], stride * height);
            change(index, plane, stride, width, height)?;
        }
    }
    Ok(())
}

fn recolour(frame: &Frame, change: impl Fn(usize, u8) -> u8) -> Result<()> {
    planes(frame, |index, plane, stride, width, _| {
        let table: [u8; 256] = std::array::from_fn(|value| change(index, value as u8));
        for row in plane.chunks_mut(stride) {
            for value in &mut row[..width] {
                *value = table[*value as usize];
            }
        }
        Ok(())
    })
}

pub(crate) fn cover(frame: &Frame, tint: Tint, share: f64) -> Result<()> {
    let share = share.clamp(0.0, 1.0) as f32;
    if share <= 0.0 {
        return Ok(());
    }
    recolour(frame, |index, value| {
        let value = f32::from(value);
        (value + (tint.channel(index) - value) * share).round() as u8
    })
}

type Visible = (f64, f64, f64, f64);

pub struct Looks {
    effects: Vec<EffectSpan>,
    grain: Vec<i8>,
    shades: [Option<(Visible, (usize, usize), Vec<u8>)>; 3],
}

impl Looks {
    pub fn new(effects: &[EffectSpan]) -> Self {
        Self { effects: effects.to_vec(), grain: Vec::new(), shades: [None, None, None] }
    }

    pub fn shake(&self, seconds: f64) -> Option<Window> {
        shake(&self.effects, seconds)
    }

    pub fn any(&self, seconds: f64) -> bool {
        self.effects
            .iter()
            .any(|effect| effect.kind != EffectKind::Shake && level(effect, seconds) > 0.0)
    }

    pub fn tears(&self, seconds: f64) -> bool {
        strongest(&self.effects, EffectKind::Glitch, seconds) > 0.0
    }

    pub(crate) fn apply(&mut self, frame: Frame, seconds: f64, visible: Visible) -> Result<Frame> {
        let frame = match tear(&self.effects, seconds) {
            Some(tear) => torn_frame(&frame, &tear)?,
            None => frame,
        };
        if let Some(tone) = tone(&self.effects, seconds) {
            recolour(&frame, |index, value| tone.map(index, value))?;
        }
        let film = strongest(&self.effects, EffectKind::Film, seconds);
        if film > 0.0 {
            self.age(&frame, film, step_at(seconds, FILM_STEPS))?;
        }
        let vignette = strongest(&self.effects, EffectKind::Vignette, seconds);
        if vignette > 0.0 {
            self.darken(&frame, vignette, visible)?;
        }
        cover(&frame, Tint::WHITE, strongest(&self.effects, EffectKind::Flash, seconds))?;
        Ok(frame)
    }

    fn age(&mut self, frame: &Frame, level: f64, step: u32) -> Result<()> {
        if self.grain.is_empty() {
            self.grain = grain();
        }
        let grain = &self.grain;
        let gain = (0.22 * level * f64::from(ONE)) as i32;
        let start = |salt: u32| (chance(step, salt) * GRAIN_SIDE as f64) as usize;
        let (across, down) = (start(1), start(2));
        let scratch = (chance(step, 3) < 0.35).then(|| chance(step, 4));
        planes(frame, |index, plane, stride, width, height| {
            let half = if index == 0 { 1 } else { 2 };
            let cell = |at: usize, from: usize| {
                (at * half * REFERENCE_HEIGHT / (height * half) / GRAIN_CELL + from) % GRAIN_SIDE
            };
            let columns: Vec<usize> = (0..width).map(|at| cell(at, across)).collect();
            for (at, row) in plane.chunks_mut(stride).enumerate() {
                let line = &grain[cell(at, down) * GRAIN_SIDE..][..GRAIN_SIDE];
                for (value, column) in row[..width].iter_mut().zip(&columns) {
                    let speck = i32::from(line[*column]);
                    let target = match index {
                        0 if speck > 0 => 235,
                        0 => 16,
                        _ => 128,
                    };
                    let old = i32::from(*value);
                    *value = (old + (target - old) * speck.abs() * gain / (127 * ONE)) as u8;
                }
            }
            if let Some(scratch) = scratch {
                let wide = (height * half * 2 / REFERENCE_HEIGHT / half).max(1);
                let from = ((scratch * width as f64) as usize).min(width - wide.min(width));
                let target = if index == 0 { 235.0 } else { 128.0 };
                for row in plane.chunks_mut(stride) {
                    for value in &mut row[from..(from + wide).min(width)] {
                        *value = (f64::from(*value) + (target - f64::from(*value)) * 0.35 * level) as u8;
                    }
                }
            }
            Ok(())
        })
    }

    fn darken(&mut self, frame: &Frame, level: f64, visible: Visible) -> Result<()> {
        let peak = (0.85 * level * f64::from(ONE)) as i32;
        let made = &mut self.shades;
        planes(frame, |index, plane, stride, width, height| {
            let size = (width, height);
            if made[index].as_ref().is_none_or(|(place, room, _)| (*place, *room) != (visible, size)) {
                made[index] = Some((visible, size, shades(width, height, visible)));
            }
            let Some((_, _, shades)) = &made[index] else {
                return Ok(());
            };
            let black = if index == 0 { 16 } else { 128 };
            for (row, shades) in plane.chunks_mut(stride).zip(shades.chunks(width)) {
                for (value, shade) in row[..width].iter_mut().zip(shades) {
                    let old = i32::from(*value);
                    *value = (old + (black - old) * i32::from(*shade) * peak / (255 * ONE)) as u8;
                }
            }
            Ok(())
        })
    }
}

fn torn_frame(frame: &Frame, tear: &Tear) -> Result<Frame> {
    let (width, height) = unsafe { ((*frame.0).width.max(0) as usize, (*frame.0).height.max(0) as usize) };
    let shifted = frame.share()?;
    let mut spare = vec![0u8; width];
    if !tear.bands.is_empty() {
        planes(&shifted, |index, plane, stride, width, height| {
            let half = if index == 0 { 1 } else { 2 };
            for band in &tear.bands {
                let even = |share: f64| (share * (height * half) as f64 / 2.0).round() as usize * 2 / half;
                let from = even(band.top).min(height);
                let until = (from + even(band.height)).min(height);
                let shift = (band.shift * (width * half) as f64 / 2.0).round() as isize * 2 / half as isize;
                for row in plane.chunks_mut(stride).take(until).skip(from) {
                    spare[..width].copy_from_slice(&row[..width]);
                    torn(&spare[..width], &mut row[..width], shift);
                }
            }
            Ok(())
        })?;
    }

    let made = Frame::blank_like(&shifted, width as u32, height as u32)?;
    let shift = (tear.split * width as f64).round() as isize;
    let (half_width, half_height) = (width.div_ceil(2), height.div_ceil(2));
    unsafe {
        let row = |of: &Frame, index: usize, at: usize, width: usize| {
            let stride = (*of.0).linesize[index].max(0) as usize;
            std::slice::from_raw_parts_mut((*of.0).data[index].add(stride * at), width)
        };
        for at in 0..half_height {
            let second = (at * 2 + 1).min(height - 1);
            let rows = Rows {
                luma: [row(&shifted, 0, at * 2, width), row(&shifted, 0, second, width)],
                blue: row(&shifted, 1, at, half_width),
                red: row(&shifted, 2, at, half_width),
            };
            let below: &mut [u8] = if second > at * 2 { row(&made, 0, second, width) } else { &mut [] };
            split(
                &rows,
                [row(&made, 0, at * 2, width), below],
                row(&made, 1, at, half_width),
                row(&made, 2, at, half_width),
                shift,
            );
        }
    }
    Ok(made)
}
