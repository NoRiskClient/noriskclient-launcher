use norisk_ipc::{ClipOverlay, Corner, OverlayKind, TextAlign, TextStyle, TextVertical};

use crate::text_style::{self, Picture};

pub const BLUR_PASSES: usize = 3;

pub const FONT: &[u8] = text_style::SMALL;

pub static PARSED: std::sync::OnceLock<Option<ab_glyph::FontRef<'static>>> =
    std::sync::OnceLock::new();

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Channel {
    Luma,
    Blue,
    Red,
}

impl Channel {
    fn value_of(self, colour: u32) -> u8 {
        let (luma, blue, red) = to_yuv(colour);
        match self {
            Channel::Luma => luma,
            Channel::Blue => blue,
            Channel::Red => red,
        }
    }

    fn scale(self) -> f32 {
        match self {
            Channel::Luma => 1.0,
            Channel::Blue | Channel::Red => 0.5,
        }
    }
}

enum Shade {
    Flat(u8),
    Each(Vec<u8>),
}

struct Stamp {
    alpha: Vec<u8>,
    shade: Shade,
}

impl Stamp {
    fn bytes(&self) -> usize {
        match &self.shade {
            Shade::Flat(_) => self.alpha.len(),
            Shade::Each(values) => self.alpha.len() + values.len(),
        }
    }
}

const MOVING_BYTES: usize = 128 * 1024 * 1024;

#[derive(Default)]
pub struct Stamps {
    made: std::collections::HashMap<(usize, usize, Channel, usize, usize), Option<Stamp>>,
    pictures: std::collections::HashMap<std::path::PathBuf, crate::sticker::Art>,
    frames: std::collections::HashMap<usize, (usize, crate::sticker::Cell)>,
    boxes: std::collections::HashMap<usize, (usize, usize)>,
    styled: std::collections::HashMap<(usize, Rect), Option<[Tint; 3]>>,
}

struct Tint {
    left: i64,
    top: i64,
    width: usize,
    pixels: Vec<(u8, u8)>,
}

pub fn is_styled(kind: &OverlayKind) -> bool {
    matches!(kind, OverlayKind::Text { style, emojis, .. } if *style != TextStyle::Plain || !emojis.is_empty())
}

impl Stamps {
    pub fn with_pictures(overlays: &[ClipOverlay]) -> anyhow::Result<Self> {
        let mut stamps = Self::default();
        for overlay in overlays {
            if let OverlayKind::Sticker { image, motion } = &overlay.kind {
                if !stamps.pictures.contains_key(image) {
                    stamps.pictures.insert(image.clone(), crate::sticker::load(image, motion.as_ref())?);
                }
            }
        }
        Ok(stamps)
    }

    pub fn turn(&mut self, index: usize, kind: &OverlayKind, seconds: f64) {
        let OverlayKind::Sticker { image, .. } = kind else {
            return;
        };
        let Some(crate::sticker::Art::Moving(sheet)) = self.pictures.get(image) else {
            return;
        };
        let frame = sheet.frame_at(seconds);
        if self.frames.get(&index).is_some_and(|(shown, _)| *shown == frame) {
            return;
        }
        self.frames.insert(index, (frame, sheet.cell(frame)));
        if self.made.values().flatten().map(Stamp::bytes).sum::<usize>() > MOVING_BYTES {
            let frames = &self.frames;
            self.made.retain(|(number, ..), _| !frames.contains_key(number));
        }
    }

    pub fn apply(&mut self, index: usize, plane: &mut Plane, rect: Rect, kind: &OverlayKind) {
        let Some(rect) = clamp(rect, plane.width, plane.height) else {
            return;
        };
        if let OverlayKind::Blur { strength } = kind {
            blur(plane, rect, *strength);
            return;
        }
        let moving = self.frames.get(&index);
        if plane.channel == Channel::Luma {
            self.boxes.insert(index, (rect.width, rect.height));
        }
        let full = match (plane.channel, self.boxes.get(&index)) {
            (Channel::Luma, _) => (rect.width, rect.height),
            (_, Some(full)) => *full,
            _ => (rect.width * 2, rect.height * 2),
        };
        let stamp = self
            .made
            .entry((index, moving.map_or(0, |(frame, _)| *frame), plane.channel, rect.width, rect.height))
            .or_insert_with(|| match kind {
                OverlayKind::Sticker { image, .. } => {
                    let (alpha, values) = match self.pictures.get(image)? {
                        crate::sticker::Art::Still(picture) => picture.pressed(rect.width, rect.height, plane.channel),
                        crate::sticker::Art::Moving(_) => moving?.1.pressed(rect.width, rect.height, plane.channel),
                    };
                    Some(Stamp { alpha, shade: Shade::Each(values) })
                }
                _ => stamp_of(kind, rect.width, rect.height, full, plane.channel),
            });
        if let Some(stamp) = stamp {
            press(plane, rect, stamp);
        }
    }

    pub fn apply_styled(&mut self, index: usize, plane: &mut Plane, rect: Rect, kind: &OverlayKind) {
        let tints = self
            .styled
            .entry((index, rect))
            .or_insert_with(|| Some(tints_of(&text_style::draw_kind(kind, rect.width, rect.height)?, rect)));
        if let Some([luma, blue, red]) = tints {
            tint(
                plane,
                match plane.channel {
                    Channel::Luma => luma,
                    Channel::Blue => blue,
                    Channel::Red => red,
                },
            );
        }
    }
}

pub fn to_yuv(colour: u32) -> (u8, u8, u8) {
    let red = ((colour >> 16) & 0xff) as f32;
    let green = ((colour >> 8) & 0xff) as f32;
    let blue = (colour & 0xff) as f32;

    let luma = 0.2126 * red + 0.7152 * green + 0.0722 * blue;
    let studio = 16.0 + luma * 219.0 / 255.0;
    let difference_blue = 128.0 + (blue - luma) * 0.5389 * 224.0 / 255.0;
    let difference_red = 128.0 + (red - luma) * 0.6350 * 224.0 / 255.0;

    (
        studio.round().clamp(0.0, 255.0) as u8,
        difference_blue.round().clamp(0.0, 255.0) as u8,
        difference_red.round().clamp(0.0, 255.0) as u8,
    )
}

pub struct Plane<'a> {
    pub data: &'a mut [u8],
    pub stride: usize,
    pub width: usize,
    pub height: usize,
    pub channel: Channel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rect {
    pub left: usize,
    pub top: usize,
    pub width: usize,
    pub height: usize,
}

pub fn covers(overlay: &ClipOverlay, seconds: f64) -> bool {
    seconds >= overlay.start_seconds && seconds < overlay.end_seconds
}

pub fn rect_in(overlay: &ClipOverlay, width: usize, height: usize) -> Option<Rect> {
    if width == 0 || height == 0 {
        return None;
    }

    let clamp = |value: f32| value.clamp(0.0, 1.0) as f64;
    let left = (clamp(overlay.left) * width as f64).floor() as usize;
    let top = (clamp(overlay.top) * height as f64).floor() as usize;
    let right = ((clamp(overlay.left) + clamp(overlay.width)) * width as f64).ceil() as usize;
    let bottom = ((clamp(overlay.top) + clamp(overlay.height)) * height as f64).ceil() as usize;

    let right = right.min(width);
    let bottom = bottom.min(height);
    if right <= left || bottom <= top {
        return None;
    }

    Some(Rect {
        left,
        top,
        width: right - left,
        height: bottom - top,
    })
}

fn stamp_of(
    kind: &OverlayKind,
    width: usize,
    height: usize,
    full: (usize, usize),
    channel: Channel,
) -> Option<Stamp> {
    let mut alpha = vec![0u8; width * height];
    let colour = match kind {
        OverlayKind::Blur { .. } | OverlayKind::Sticker { .. } => return None,
        OverlayKind::Box { colour } => {
            alpha.fill(u8::MAX);
            *colour
        }
        OverlayKind::Arrow {
            colour,
            thickness,
            towards,
        } => {
            arrow(&mut alpha, width, height, *thickness as f64 * channel.scale() as f64, *towards);
            *colour
        }
        OverlayKind::Text {
            content,
            size,
            colour,
            align,
            vertical,
            style: _,
            emojis: _,
        } => {
            if !text(&mut alpha, width, height, full, content, *size, (*align, *vertical), channel.scale()) {
                return None;
            }
            *colour
        }
    };
    Some(Stamp {
        alpha,
        shade: Shade::Flat(channel.value_of(colour)),
    })
}

fn tints_of(picture: &Picture, rect: Rect) -> [Tint; 3] {
    let left = rect.left as i64 + picture.left;
    let top = rect.top as i64 + picture.top;
    [Channel::Luma, Channel::Blue, Channel::Red].map(|channel| {
        let cell = if channel == Channel::Luma { 1 } else { 2 };
        let (first, last) = (left.div_euclid(cell), (left + picture.width as i64 - 1).div_euclid(cell));
        let (upper, lower) = (top.div_euclid(cell), (top + picture.height as i64 - 1).div_euclid(cell));
        let mut pixels = Vec::with_capacity(((last - first + 1) * (lower - upper + 1)) as usize);
        for y in upper..=lower {
            for x in first..=last {
                let mut sum = [0u32; 4];
                for (down, right) in (0..cell).flat_map(|down| (0..cell).map(move |right| (down, right))) {
                    let (from_x, from_y) = (x * cell + right - left, y * cell + down - top);
                    if from_x < 0 || from_y < 0 || from_x >= picture.width as i64 || from_y >= picture.height as i64 {
                        continue;
                    }
                    let at = (from_y as usize * picture.width + from_x as usize) * 4;
                    for (slot, part) in sum.iter_mut().zip(&picture.pixels[at..at + 4]) {
                        *slot += *part as u32;
                    }
                }
                let cells = (cell * cell) as u32;
                let alpha = (sum[3] + cells / 2) / cells;
                let plain = |part: u32| (part * 255 + sum[3] / 2).checked_div(sum[3]).unwrap_or(0).min(255);
                let colour = plain(sum[0]) << 16 | plain(sum[1]) << 8 | plain(sum[2]);
                pixels.push((channel.value_of(colour), alpha as u8));
            }
        }
        Tint { left: first, top: upper, width: (last - first + 1) as usize, pixels }
    })
}

fn tint(plane: &mut Plane, stamp: &Tint) {
    let first = stamp.left.max(0);
    let last = (stamp.left + stamp.width as i64).min(plane.width as i64);
    if last <= first {
        return;
    }
    let skipped = (first - stamp.left) as usize;
    let count = (last - first) as usize;
    for (row, cover) in stamp.pixels.chunks_exact(stamp.width).enumerate() {
        let y = stamp.top + row as i64;
        if y < 0 || y >= plane.height as i64 {
            continue;
        }
        let start = y as usize * plane.stride + first as usize;
        let row = &mut plane.data[start..start + count];
        for (slot, &(value, alpha)) in row.iter_mut().zip(&cover[skipped..skipped + count]) {
            let (value, alpha) = (value as u32, alpha as u32);
            *slot = ((*slot as u32 * (255 - alpha) + value * alpha + 127) / 255) as u8;
        }
    }
}

fn press(plane: &mut Plane, rect: Rect, stamp: &Stamp) {
    match &stamp.shade {
        Shade::Flat(value) => blend(plane, rect, &stamp.alpha, |_| *value),
        Shade::Each(values) => blend(plane, rect, &stamp.alpha, |at| values[at]),
    }
}

fn blend(plane: &mut Plane, rect: Rect, alpha: &[u8], value_at: impl Fn(usize) -> u8) {
    for y in 0..rect.height {
        let start = (rect.top + y) * plane.stride + rect.left;
        let row = &mut plane.data[start..start + rect.width];
        let first = y * rect.width;
        let cover = &alpha[first..first + rect.width];
        for (x, (slot, &alpha)) in row.iter_mut().zip(cover).enumerate() {
            match alpha {
                0 => {}
                u8::MAX => *slot = value_at(first + x),
                alpha => {
                    let alpha = alpha as u32;
                    let value = value_at(first + x) as u32;
                    *slot = ((*slot as u32 * (255 - alpha) + value * alpha + 127) / 255) as u8;
                }
            }
        }
    }
}

fn text(
    alpha: &mut [u8],
    width: usize,
    height: usize,
    (full_width, full_height): (usize, usize),
    content: &str,
    size: u32,
    (align, vertical): (TextAlign, TextVertical),
    scale: f32,
) -> bool {
    use ab_glyph::{Font, ScaleFont};

    let Some(font) = PARSED
        .get_or_init(|| ab_glyph::FontRef::try_from_slice(FONT).ok())
        .as_ref()
    else {
        log::error!("The bundled font could not be read, so text overlays are skipped");
        return false;
    };

    let content = content.trim();
    if content.is_empty() {
        return false;
    }

    let size = size.clamp(4, 512) as f32;
    let whole = font.as_scaled(ab_glyph::PxScale::from(size));
    let scaled = font.as_scaled(ab_glyph::PxScale::from((size * scale).max(1.0)));
    let line_height = scaled.height() + scaled.line_gap();
    let glyph_height = scaled.ascent() - scaled.descent();

    let letters: Vec<(char, f32)> = content
        .chars()
        .map(|letter| (letter, whole.h_advance(font.glyph_id(letter))))
        .collect();
    let mut lines: Vec<(Vec<(ab_glyph::GlyphId, f32)>, f32)> = crate::wrap::rows(&letters, full_width as f32)
        .into_iter()
        .map(|row| {
            let mut pen = 0.0;
            let glyphs = letters[row.start..row.seen]
                .iter()
                .map(|(letter, _)| {
                    let glyph_id = font.glyph_id(*letter);
                    let at = pen;
                    pen += scaled.h_advance(glyph_id);
                    (glyph_id, at)
                })
                .collect();
            (glyphs, pen)
        })
        .collect();

    let whole_glyph = whole.ascent() - whole.descent();
    let whole_line = whole.height() + whole.line_gap();
    let fitting = ((full_height as f32 - whole_glyph) / whole_line).floor().max(0.0) as usize + 1;
    lines.truncate(fitting.min(lines.len()));
    let block = glyph_height + line_height * (lines.len() - 1) as f32;
    let spare_height = (height as f32 - block).max(0.0);
    let top = match vertical {
        TextVertical::Top => 0.0,
        TextVertical::Center => spare_height / 2.0,
        TextVertical::Bottom => spare_height,
    };

    for (row, (glyphs, line_width)) in lines.iter().enumerate() {
        let spare = (width as f32 - line_width).max(0.0);
        let offset = match align {
            TextAlign::Left => 0.0,
            TextAlign::Center => spare / 2.0,
            TextAlign::Right => spare,
        };
        let baseline = top + scaled.ascent() + line_height * row as f32;
        for &(glyph_id, x) in glyphs {
            let glyph = glyph_id.with_scale_and_position(
                scaled.scale(),
                ab_glyph::point(offset + x, baseline),
            );
            let Some(outline) = font.outline_glyph(glyph) else {
                continue;
            };
            let bounds = outline.px_bounds();
            outline.draw(|x, y, coverage| {
                let at_x = bounds.min.x as i64 + x as i64;
                let at_y = bounds.min.y as i64 + y as i64;
                if at_x < 0 || at_y < 0 {
                    return;
                }
                let (at_x, at_y) = (at_x as usize, at_y as usize);
                if at_x >= width || at_y >= height {
                    return;
                }
                let slot = &mut alpha[at_y * width + at_x];
                let cover = (coverage.clamp(0.0, 1.0) * 255.0).round() as u8;
                *slot = (*slot).max(cover);
            });
        }
    }
    true
}

const ARROW_HEAD_SHARE: f64 = 0.3;
const ARROW_HEAD_PER_THICKNESS: f64 = 3.0;
const ARROW_WING_SHARE: f64 = 0.6;

fn heading(towards: Corner) -> (i8, i8) {
    match towards {
        Corner::TopLeft => (-1, -1),
        Corner::TopRight => (1, -1),
        Corner::BottomLeft => (-1, 1),
        Corner::BottomRight => (1, 1),
        Corner::Top => (0, -1),
        Corner::Right => (1, 0),
        Corner::Bottom => (0, 1),
        Corner::Left => (-1, 0),
    }
}

fn ends(size: f64, way: i8, wing: f64) -> (f64, f64) {
    let last = size - 1.0;
    match way {
        1 => (0.0, (last - wing).max(0.0)),
        -1 => (last, wing.min(last)),
        _ => (last / 2.0, last / 2.0),
    }
}

pub fn arrow(alpha: &mut [u8], columns: usize, rows: usize, thickness: f64, towards: Corner) {
    let (width, height) = (columns as f64, rows as f64);

    let thickness = thickness.max(1.0).min(width.min(height));
    let half = thickness / 2.0;
    let head = (width.min(height) * ARROW_HEAD_SHARE)
        .max(thickness * ARROW_HEAD_PER_THICKNESS)
        .min(width.min(height) / 2.0);
    let wing = head * ARROW_WING_SHARE;

    let (way_x, way_y) = heading(towards);
    let (tail_x, tip_x) = ends(width, way_x, wing);
    let (tail_y, tip_y) = ends(height, way_y, wing);
    let (run_x, run_y) = (tip_x - tail_x, tip_y - tail_y);
    let length = run_x.hypot(run_y).max(1.0);
    let (unit_x, unit_y) = (run_x / length, run_y / length);
    let head = head.min(length);
    let neck = length - head;

    for y in 0..rows {
        for x in 0..columns {
            let along_x = x as f64 - tail_x;
            let along_y = y as f64 - tail_y;

            let forward = along_x * unit_x + along_y * unit_y;
            let aside = (along_x * unit_y - along_y * unit_x).abs();

            let shaft = if (0.0..=neck).contains(&forward) {
                (half + 0.5 - aside).clamp(0.0, 1.0)
            } else {
                0.0
            };

            let back = length - forward;
            let tip = if (0.0..=head).contains(&back) {
                (back / head * wing + 0.5 - aside).clamp(0.0, 1.0)
            } else {
                0.0
            };

            let cover = (shaft.max(tip) * 255.0).round() as u8;
            let slot = &mut alpha[y * columns + x];
            *slot = (*slot).max(cover);
        }
    }
}

fn clamp(rect: Rect, width: usize, height: usize) -> Option<Rect> {
    let left = rect.left.min(width);
    let top = rect.top.min(height);
    let right = (rect.left + rect.width).min(width);
    let bottom = (rect.top + rect.height).min(height);
    if right <= left || bottom <= top {
        return None;
    }
    Some(Rect {
        left,
        top,
        width: right - left,
        height: bottom - top,
    })
}

pub(crate) fn blur(plane: &mut Plane, rect: Rect, strength: u32) {
    let radius = ((strength.clamp(1, 64) as f32 * plane.channel.scale()) as usize).max(1);
    if rect.width == 0 || rect.height == 0 {
        return;
    }

    let mut prefix = Vec::with_capacity(rect.width.max(rect.height) + 1);
    let mut column = vec![0u8; rect.height];
    for _ in 0..BLUR_PASSES {
        for y in rect.top..rect.top + rect.height {
            let start = y * plane.stride + rect.left;
            smear(&mut plane.data[start..start + rect.width], radius, &mut prefix);
        }

        for x in rect.left..rect.left + rect.width {
            for (index, slot) in column.iter_mut().enumerate() {
                *slot = plane.data[(rect.top + index) * plane.stride + x];
            }
            smear(&mut column, radius, &mut prefix);
            for (index, value) in column.iter().enumerate() {
                plane.data[(rect.top + index) * plane.stride + x] = *value;
            }
        }
    }
}

fn smear(line: &mut [u8], radius: usize, prefix: &mut Vec<u32>) {
    prefix.clear();
    prefix.push(0);
    let mut total = 0u32;
    for value in line.iter() {
        total += *value as u32;
        prefix.push(total);
    }

    let length = line.len();
    for (x, slot) in line.iter_mut().enumerate() {
        let from = x.saturating_sub(radius);
        let to = (x + radius + 1).min(length);
        *slot = ((prefix[to] - prefix[from]) / (to - from) as u32) as u8;
    }
}

pub fn halve(rect: Rect, width: usize, height: usize) -> Rect {
    let left = (rect.left / 2).min(width);
    let top = (rect.top / 2).min(height);
    let right = (rect.left + rect.width).div_ceil(2).min(width);
    let bottom = (rect.top + rect.height).div_ceil(2).min(height);
    Rect {
        left,
        top,
        width: right.saturating_sub(left),
        height: bottom.saturating_sub(top),
    }
}
