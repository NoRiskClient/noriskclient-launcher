use std::collections::HashMap;
use std::sync::OnceLock;

use ab_glyph::{Font, FontRef, GlyphId, ScaleFont};
use norisk_ipc::{Emoji, OverlayKind, TextAlign, TextStyle, TextVertical};
use serde::Deserialize;

pub const SMALL: &[u8] = include_bytes!("../../../../public/fonts/smallcaps.ttf");
const BOLD: &[u8] = include_bytes!("../../../../public/fonts/clip-bold.ttf");
const HAND: &[u8] = include_bytes!("../../../../public/fonts/clip-hand.ttf");
const PIXEL: &[u8] = include_bytes!("../../../../public/fonts/clip-pixel.ttf");
const RETRO: &[u8] = include_bytes!("../../../../public/fonts/clip-retro.ttf");

const RECIPES: &str = include_str!("../../../../src/components/clips/editor/textStyles.json");

pub const RING: usize = 24;
pub const SWEEP: usize = 24;
const BLUR_PASSES: usize = 3;
const OVERHANG: f32 = 0.5;
const GRADIENT: (f32, f32) = (0.2, 0.8);
const BRIGHT: f64 = 0.4;
const DARK: f64 = 0.12;
const GREY: f64 = 0.15;
const TURN: f64 = 50.0;
const EMOJI_SIDE: f32 = 0.9;
const EMOJI_LETTER: char = '\u{fffc}';

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Typeface {
    Small,
    Bold,
    Hand,
    Pixel,
    Retro,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Shade {
    Colour,
    Contrast,
    Deep,
    Pale,
    Turned,
    Black,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Recipe {
    pub font: Typeface,
    pub fill: Vec<Shade>,
    #[serde(default)]
    pub plate: Option<Plate>,
    pub inks: Vec<Ink>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plate {
    pub colour: Shade,
    pub side: f32,
    pub above: f32,
    pub round: f32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ink {
    pub colour: Shade,
    #[serde(default)]
    pub right: f32,
    #[serde(default)]
    pub down: f32,
    #[serde(default)]
    pub grow: f32,
    #[serde(default)]
    pub blur: f32,
    #[serde(default)]
    pub sweep: bool,
    #[serde(default = "full")]
    pub strength: f32,
}

fn full() -> f32 {
    1.0
}

impl Ink {
    fn reach(&self) -> f32 {
        self.right.abs().max(self.down.abs()) + self.grow + 3.0 * self.blur
    }

    fn steps(&self, size: f32) -> Vec<(f32, f32)> {
        let (right, down, grow) = (self.right * size, self.down * size, self.grow * size);
        if self.sweep {
            return (1..=SWEEP)
                .map(|step| step as f32 / SWEEP as f32)
                .map(|part| (right * part, down * part))
                .collect();
        }
        if grow <= 0.0 {
            return vec![(right, down)];
        }
        let around = |count: usize, radius: f32| {
            (0..count).map(move |step| {
                let angle = std::f32::consts::TAU * step as f32 / count as f32;
                (right + radius * angle.cos(), down + radius * angle.sin())
            })
        };
        around(RING, grow).chain(around(RING / 2, grow / 2.0)).collect()
    }
}

pub fn recipe(style: TextStyle) -> Option<&'static Recipe> {
    static BOOK: OnceLock<HashMap<TextStyle, Recipe>> = OnceLock::new();
    BOOK.get_or_init(|| {
        serde_json::from_str(RECIPES).unwrap_or_else(|e| {
            log::error!("The text styles could not be read, so styled text is skipped: {e}");
            HashMap::new()
        })
    })
    .get(&style)
}

pub fn font(face: Typeface) -> Option<&'static FontRef<'static>> {
    static FONTS: [OnceLock<Option<FontRef<'static>>>; 5] = [const { OnceLock::new() }; 5];
    let (slot, bytes) = match face {
        Typeface::Small => (0, SMALL),
        Typeface::Bold => (1, BOLD),
        Typeface::Hand => (2, HAND),
        Typeface::Pixel => (3, PIXEL),
        Typeface::Retro => (4, RETRO),
    };
    FONTS[slot].get_or_init(|| FontRef::try_from_slice(bytes).ok()).as_ref()
}

fn split(colour: u32) -> [f64; 3] {
    [16, 8, 0].map(|shift| ((colour >> shift) & 0xff) as f64)
}

fn join(parts: [f64; 3]) -> u32 {
    parts
        .iter()
        .fold(0, |sum, part| (sum << 8) | part.round().clamp(0.0, 255.0) as u32)
}

fn mix(colour: u32, other: u32, share: f64) -> u32 {
    let (from, to) = (split(colour), split(other));
    join([0, 1, 2].map(|i| from[i] + (to[i] - from[i]) * share))
}

fn brightness(colour: u32) -> f64 {
    let [red, green, blue] = split(colour);
    (0.2126 * red + 0.7152 * green + 0.0722 * blue) / 255.0
}

fn turned(colour: u32) -> u32 {
    let [red, green, blue] = split(colour);
    let high = red.max(green).max(blue);
    let spread = high - red.min(green).min(blue);
    if high <= 0.0 || spread / high < GREY {
        let other = if brightness(colour) >= BRIGHT { 0x000000 } else { 0xffffff };
        return mix(colour, other, 0.45);
    }
    let sector = if high == red {
        (green - blue) / spread
    } else if high == green {
        2.0 + (blue - red) / spread
    } else {
        4.0 + (red - green) / spread
    };
    let hue = (sector * 60.0 + TURN).rem_euclid(360.0) / 60.0;
    join([5.0, 3.0, 1.0].map(|offset| {
        let at = (offset + hue) % 6.0;
        high - spread * at.min(4.0 - at).clamp(0.0, 1.0)
    }))
}

pub fn shade(colour: u32, shade: Shade) -> u32 {
    let colour = colour & 0xff_ffff;
    match shade {
        Shade::Colour => colour,
        Shade::Contrast if brightness(colour) >= BRIGHT => 0x101014,
        Shade::Contrast => 0xffffff,
        Shade::Deep if brightness(colour) < DARK => mix(colour, 0xffffff, 0.55),
        Shade::Deep => mix(colour, 0x000000, 0.7),
        Shade::Pale => mix(colour, 0xffffff, 0.8),
        Shade::Turned => turned(colour),
        Shade::Black => 0x000000,
    }
}

pub struct Wording<'a> {
    pub content: &'a str,
    pub size: u32,
    pub colour: u32,
    pub align: TextAlign,
    pub vertical: TextVertical,
    pub emojis: &'a [Emoji],
}

pub struct Picture {
    pub left: i64,
    pub top: i64,
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u8>,
}

#[derive(Clone, Copy)]
enum Mark {
    Glyph(Typeface, GlyphId),
    Emoji(usize),
}

struct Line {
    marks: Vec<(Mark, f32)>,
    width: f32,
    left: f32,
    top: f32,
}

fn glyph(face: Typeface, character: char) -> Option<(Typeface, GlyphId)> {
    let own = font(face)?.glyph_id(character);
    if own.0 != 0 {
        return Some((face, own));
    }
    Some((Typeface::Small, font(Typeface::Small)?.glyph_id(character)))
}

fn emoji_at(rest: &str, emojis: &[Emoji]) -> Option<(usize, usize)> {
    emojis
        .iter()
        .enumerate()
        .filter(|(_, emoji)| !emoji.text.is_empty() && rest.starts_with(emoji.text.as_str()))
        .map(|(index, emoji)| (index, emoji.text.len()))
        .max_by_key(|(_, length)| *length)
}

fn lay_out(words: &Wording, face: Typeface, size: f32, width: f32, height: f32) -> Option<Vec<Line>> {
    let mut letters = Vec::new();
    let mut marks = Vec::new();
    let mut rest = words.content.trim();
    while let Some(letter) = rest.chars().next() {
        if let Some((index, length)) = emoji_at(rest, words.emojis) {
            letters.push((EMOJI_LETTER, size));
            marks.push(Mark::Emoji(index));
            rest = &rest[length..];
            continue;
        }
        let (face, id) = glyph(face, letter)?;
        letters.push((letter, font(face)?.as_scaled(size).h_advance(id)));
        marks.push(Mark::Glyph(face, id));
        rest = &rest[letter.len_utf8()..];
    }
    let mut lines: Vec<(Vec<(Mark, f32)>, f32)> = crate::wrap::rows(&letters, width)
        .into_iter()
        .map(|row| {
            let mut pen = 0.0;
            let placed = (row.start..row.seen)
                .map(|at| {
                    let left = pen;
                    pen += letters[at].1;
                    (marks[at], left)
                })
                .collect();
            (placed, pen)
        })
        .collect();

    let fitting = (height / size).floor().max(1.0) as usize;
    lines.truncate(fitting);
    let spare = (height - size * lines.len() as f32).max(0.0);
    let top = match words.vertical {
        TextVertical::Top => 0.0,
        TextVertical::Center => spare / 2.0,
        TextVertical::Bottom => spare,
    };
    Some(
        lines
            .into_iter()
            .enumerate()
            .map(|(row, (marks, line))| {
                let spare = (width - line).max(0.0);
                let left = match words.align {
                    TextAlign::Left => 0.0,
                    TextAlign::Center => spare / 2.0,
                    TextAlign::Right => spare,
                };
                Line { marks, width: line, left, top: top + size * row as f32 }
            })
            .collect(),
    )
}

pub fn draw_kind(kind: &OverlayKind, width: usize, height: usize) -> Option<Picture> {
    let OverlayKind::Text { content, size, colour, align, vertical, style, emojis } = kind else {
        return None;
    };
    let words = Wording {
        content,
        size: *size,
        colour: *colour,
        align: *align,
        vertical: *vertical,
        emojis,
    };
    draw(*style, &words, width, height)
}

fn plain() -> &'static Recipe {
    static PLAIN: OnceLock<Recipe> = OnceLock::new();
    PLAIN.get_or_init(|| Recipe { font: Typeface::Small, fill: vec![Shade::Colour], plate: None, inks: Vec::new() })
}

pub fn draw(style: TextStyle, words: &Wording, width: usize, height: usize) -> Option<Picture> {
    let boxed = style == TextStyle::Plain && !words.emojis.is_empty();
    let recipe = if boxed { plain() } else { recipe(style)? };
    if words.content.trim().is_empty() || width == 0 || height == 0 {
        return None;
    }
    let size = words.size.clamp(4, 512) as f32;
    let lines = lay_out(words, recipe.font, size, width as f32, height as f32)?;

    let plate_reach = recipe.plate.as_ref().map_or(0.0, |plate| plate.side.max(plate.above));
    let reach = recipe.inks.iter().map(Ink::reach).fold(plate_reach, f32::max);
    let margin = (reach + OVERHANG) * size;
    let left = (lines.iter().map(|line| line.left).fold(f32::MAX, f32::min) - margin).floor();
    let right = (lines.iter().map(|line| line.left + line.width).fold(0.0, f32::max) + margin).ceil();
    let top = (lines.first()?.top - margin).floor();
    let bottom = (lines.last()?.top + size + margin).ceil();
    let (left, top, right, bottom) =
        if boxed { (0.0, 0.0, width as f32, height as f32) } else { (left, top, right, bottom) };
    let mut sheet = Sheet::new((right - left) as usize, (bottom - top) as usize);

    if let Some(plate) = &recipe.plate {
        let colour = shade(words.colour, plate.colour);
        for line in lines.iter().filter(|line| line.width > 0.0) {
            sheet.plate(
                (line.left - left - plate.side * size, line.top - top - plate.above * size),
                (line.width + 2.0 * plate.side * size, size * (1.0 + 2.0 * plate.above)),
                plate.round * size,
                colour,
            );
        }
    }

    let letters = letters(&lines, size, (left, top), sheet.width, sheet.height)?;
    for ink in &recipe.inks {
        let mut mask = spread(&letters, sheet.width, sheet.height, &ink.steps(size));
        if ink.blur > 0.0 {
            soften(&mut mask, sheet.width, sheet.height, ink.blur * size);
        }
        let colour = shade(words.colour, ink.colour);
        sheet.ink(&mask, ink.strength, |_| colour);
    }

    let first = shade(words.colour, *recipe.fill.first()?);
    let last = shade(words.colour, *recipe.fill.last()?);
    let tops: Vec<f32> = lines.iter().map(|line| line.top - top).collect();
    sheet.ink(&letters, 1.0, |y| {
        let at = y as f32 + 0.5;
        let line = tops.iter().rev().find(|top| at >= **top).unwrap_or(&tops[0]);
        let share = ((at - line) / size - GRADIENT.0) / (GRADIENT.1 - GRADIENT.0);
        mix(first, last, share.clamp(0.0, 1.0) as f64)
    });

    let inset = size * (1.0 - EMOJI_SIDE) / 2.0;
    let mut pictures: HashMap<usize, Option<EmojiPicture>> = HashMap::new();
    for line in &lines {
        for &(mark, x) in &line.marks {
            let Mark::Emoji(index) = mark else {
                continue;
            };
            let picture = pictures.entry(index).or_insert_with(|| EmojiPicture::read(&words.emojis[index]));
            if let Some(picture) = picture {
                sheet.emoji(picture, (line.left + x - left + inset, line.top - top + inset), size * EMOJI_SIDE);
            }
        }
    }

    Some(sheet.trimmed(left as i64, top as i64))
}

struct EmojiPicture {
    width: usize,
    height: usize,
    pixels: Vec<u8>,
}

impl EmojiPicture {
    fn read(emoji: &Emoji) -> Option<Self> {
        crate::picture::pixels_of(&emoji.image)
            .inspect_err(|e| log::error!("An emoji could not be read, so it is left out: {e:#}"))
            .ok()
            .map(|((width, height), pixels)| Self { width, height, pixels })
    }
}

fn overlaps(at: usize, start: f32, scale: f32, whole: usize) -> Vec<(usize, f32)> {
    let middle = (at as f32 + 0.5 - start) * scale;
    let reach = scale.max(1.0) / 2.0;
    let (from, to) = (middle - reach, middle + reach);
    (from.floor().max(0.0) as usize..(to.ceil().max(0.0) as usize).min(whole))
        .map(|cell| (cell, (to.min(cell as f32 + 1.0) - from.max(cell as f32)) / (to - from)))
        .filter(|(_, share)| *share > 0.0)
        .collect()
}

fn letters(lines: &[Line], size: f32, origin: (f32, f32), width: usize, height: usize) -> Option<Vec<f32>> {
    let mut mask = vec![0.0f32; width * height];
    for line in lines {
        for &(mark, x) in &line.marks {
            let Mark::Glyph(face, id) = mark else {
                continue;
            };
            let font = font(face)?;
            let baseline = line.top + font.as_scaled(size).ascent();
            let glyph = id.with_scale_and_position(
                size,
                ab_glyph::point(line.left + x - origin.0, baseline - origin.1),
            );
            let Some(outline) = font.outline_glyph(glyph) else {
                continue;
            };
            let bounds = outline.px_bounds();
            outline.draw(|x, y, cover| {
                let x = bounds.min.x as i64 + x as i64;
                let y = bounds.min.y as i64 + y as i64;
                if x < 0 || y < 0 || x >= width as i64 || y >= height as i64 {
                    return;
                }
                let slot = &mut mask[y as usize * width + x as usize];
                *slot = slot.max(cover.clamp(0.0, 1.0));
            });
        }
    }
    Some(mask)
}

fn spread(mask: &[f32], width: usize, height: usize, steps: &[(f32, f32)]) -> Vec<f32> {
    let mut out = vec![0.0f32; mask.len()];
    let inked: Vec<Option<(usize, usize)>> = mask
        .chunks_exact(width)
        .map(|row| {
            let first = row.iter().position(|cover| *cover > 0.0)?;
            let last = row.iter().rposition(|cover| *cover > 0.0)?;
            Some((first, last))
        })
        .collect();

    for &(right, down) in steps {
        let (across, along) = (right.floor(), down.floor());
        let (part_x, part_y) = (right - across, down - along);
        let weights = [
            (0i64, 0i64, (1.0 - part_x) * (1.0 - part_y)),
            (1, 0, part_x * (1.0 - part_y)),
            (0, 1, (1.0 - part_x) * part_y),
            (1, 1, part_x * part_y),
        ];
        for y in 0..height {
            let from = y as i64 - along as i64;
            let rows = [from, from - 1].map(|row| {
                usize::try_from(row).ok().and_then(|row| Some((row, (*inked.get(row)?)?)))
            });
            let Some(first) = rows.iter().flatten().map(|(_, (first, _))| *first).min() else {
                continue;
            };
            let last = rows.iter().flatten().map(|(_, (_, last))| *last).max().unwrap_or(first);
            let start = (first as i64 + across as i64).max(0);
            let end = (last as i64 + across as i64 + 1).min(width as i64 - 1);
            for x in start..=end {
                let mut cover = 0.0;
                for (shift_x, shift_y, weight) in weights {
                    let Some((row, _)) = rows[shift_y as usize] else {
                        continue;
                    };
                    let column = x - across as i64 - shift_x;
                    if (0..width as i64).contains(&column) {
                        cover += mask[row * width + column as usize] * weight;
                    }
                }
                let slot = &mut out[y * width + x as usize];
                *slot = slot.max(cover);
            }
        }
    }
    out
}

fn soften(mask: &mut [f32], width: usize, height: usize, sigma: f32) {
    let reach = (sigma * (12.0 / BLUR_PASSES as f32).sqrt() / 2.0).max(0.5);
    let mut sums = Vec::new();
    let mut column = vec![0.0; height];
    for _ in 0..BLUR_PASSES {
        for row in mask.chunks_exact_mut(width) {
            average(row, reach, &mut sums);
        }
        for x in 0..width {
            for (y, slot) in column.iter_mut().enumerate() {
                *slot = mask[y * width + x];
            }
            average(&mut column, reach, &mut sums);
            for (y, value) in column.iter().enumerate() {
                mask[y * width + x] = *value;
            }
        }
    }
}

fn average(line: &mut [f32], reach: f32, sums: &mut Vec<f64>) {
    sums.clear();
    sums.push(0.0);
    let mut total = 0.0f64;
    for value in line.iter() {
        total += *value as f64;
        sums.push(total);
    }
    if total == 0.0 {
        return;
    }
    let end = line.len() as f32;
    let until = |at: f32| {
        let at = at.clamp(0.0, end);
        let whole = (at as usize).min(line.len() - 1);
        sums[whole] + (sums[whole + 1] - sums[whole]) * (at - whole as f32) as f64
    };
    let smoothed: Vec<f32> = (0..line.len())
        .map(|x| {
            let middle = x as f32 + 0.5;
            ((until(middle + reach) - until(middle - reach)) / (2.0 * reach) as f64) as f32
        })
        .collect();
    line.copy_from_slice(&smoothed);
}

struct Sheet {
    width: usize,
    height: usize,
    pixels: Vec<[f32; 4]>,
}

impl Sheet {
    fn new(width: usize, height: usize) -> Self {
        Self { width, height, pixels: vec![[0.0; 4]; width * height] }
    }

    fn lay(&mut self, at: usize, colour: u32, cover: f32) {
        let parts = split(colour);
        let under = &mut self.pixels[at];
        for (slot, part) in under.iter_mut().zip(parts) {
            *slot = *slot * (1.0 - cover) + part as f32 * cover;
        }
        under[3] = under[3] * (1.0 - cover) + 255.0 * cover;
    }

    fn ink(&mut self, mask: &[f32], strength: f32, colour: impl Fn(usize) -> u32) {
        for y in 0..self.height {
            let colour = colour(y);
            for at in y * self.width..(y + 1) * self.width {
                let cover = (mask[at] * strength).clamp(0.0, 1.0);
                if cover > 0.0 {
                    self.lay(at, colour, cover);
                }
            }
        }
    }

    fn emoji(&mut self, picture: &EmojiPicture, (left, top): (f32, f32), side: f32) {
        let scale = picture.width.max(picture.height) as f32 / side;
        let left = left + (side - picture.width as f32 / scale) / 2.0;
        let top = top + (side - picture.height as f32 / scale) / 2.0;
        let cells = |start: f32, whole: usize, end: usize| {
            let first = (start - 0.5).floor().max(0.0) as usize;
            let last = ((start + whole as f32 / scale + 0.5).ceil().max(0.0) as usize).min(end);
            (first..last).map(|at| (at, overlaps(at, start, scale, whole))).collect::<Vec<_>>()
        };
        let columns = cells(left, picture.width, self.width);
        for (y, down) in cells(top, picture.height, self.height) {
            for (x, across) in &columns {
                let mut sum = [0.0f32; 4];
                for (row, tall) in &down {
                    for (column, wide) in across {
                        let at = (row * picture.width + column) * 4;
                        let cover = tall * wide * picture.pixels[at + 3] as f32 / 255.0;
                        for (slot, part) in sum.iter_mut().zip(&picture.pixels[at..at + 3]) {
                            *slot += *part as f32 * cover;
                        }
                        sum[3] += cover;
                    }
                }
                if sum[3] > 0.0 {
                    let cover = sum[3].min(1.0);
                    let under = &mut self.pixels[y * self.width + x];
                    for (slot, part) in under.iter_mut().zip([sum[0], sum[1], sum[2], 255.0 * cover]) {
                        *slot = *slot * (1.0 - cover) + part;
                    }
                }
            }
        }
    }

    fn plate(&mut self, (left, top): (f32, f32), (width, height): (f32, f32), round: f32, colour: u32) {
        let round = round.min(width / 2.0).min(height / 2.0);
        let (middle_x, middle_y) = (left + width / 2.0, top + height / 2.0);
        let columns = left.floor().max(0.0) as usize..((left + width).ceil().max(0.0) as usize).min(self.width);
        let rows = top.floor().max(0.0) as usize..((top + height).ceil().max(0.0) as usize).min(self.height);
        for y in rows {
            for x in columns.clone() {
                let out_x = (x as f32 + 0.5 - middle_x).abs() - (width / 2.0 - round);
                let out_y = (y as f32 + 0.5 - middle_y).abs() - (height / 2.0 - round);
                let apart = out_x.max(0.0).hypot(out_y.max(0.0)) + out_x.max(out_y).min(0.0) - round;
                let cover = (0.5 - apart).clamp(0.0, 1.0);
                if cover > 0.0 {
                    self.lay(y * self.width + x, colour, cover);
                }
            }
        }
    }

    fn trimmed(self, left: i64, top: i64) -> Picture {
        let seen = |pixel: &[f32; 4]| pixel[3] >= 0.5;
        let rows: Vec<&[[f32; 4]]> = self.pixels.chunks_exact(self.width).collect();
        let first_row = rows.iter().position(|row| row.iter().any(seen)).unwrap_or(0);
        let last_row = rows.iter().rposition(|row| row.iter().any(seen)).unwrap_or(0);
        let first = rows.iter().filter_map(|row| row.iter().position(seen)).min().unwrap_or(0);
        let last = rows.iter().filter_map(|row| row.iter().rposition(seen)).max().unwrap_or(0);
        let pixels = rows[first_row..=last_row]
            .iter()
            .flat_map(|row| &row[first..=last])
            .flat_map(|pixel| pixel.map(|part| part.round().clamp(0.0, 255.0) as u8))
            .collect();
        Picture {
            left: left + first as i64,
            top: top + first_row as i64,
            width: last - first + 1,
            height: last_row - first_row + 1,
            pixels,
        }
    }
}
