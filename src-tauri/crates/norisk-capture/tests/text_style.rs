#![cfg(any(windows, target_os = "linux"))]

use norisk_capture::overlay::{halve, is_styled, Channel, Plane, Rect, Stamps};
use norisk_capture::text_style::*;
use norisk_ipc::{Emoji, OverlayKind, TextAlign, TextStyle, TextVertical};

const STYLES: [TextStyle; 11] = [
    TextStyle::Outline,
    TextStyle::Shadow,
    TextStyle::Box,
    TextStyle::Label,
    TextStyle::Neon,
    TextStyle::Pixel,
    TextStyle::Block,
    TextStyle::Gradient,
    TextStyle::Caption,
    TextStyle::Hand,
    TextStyle::Retro,
];

fn words(content: &str, size: u32, colour: u32) -> Wording<'_> {
    Wording {
        content,
        size,
        colour,
        align: TextAlign::Center,
        vertical: TextVertical::Center,
        emojis: &[],
    }
}

fn kind(content: &str, style: TextStyle) -> OverlayKind {
    OverlayKind::Text {
        content: content.into(),
        size: 32,
        colour: 0xffcc00,
        align: TextAlign::Center,
        vertical: TextVertical::Center,
        style,
        emojis: Vec::new(),
    }
}

fn paint(stamps: &mut Stamps, data: &mut [u8], stride: usize, size: (usize, usize), channel: Channel, rect: Rect, kind: &OverlayKind) {
    let mut plane = Plane { data, stride, width: size.0, height: size.1, channel };
    stamps.apply_styled(0, &mut plane, rect, kind);
}

#[test]
fn every_style_draws_something_of_its_own() {
    let drawn: Vec<Picture> = STYLES
        .iter()
        .map(|style| draw(*style, &words("Abc", 60, 0xffcc00), 400, 200).unwrap())
        .collect();
    for (first, one) in drawn.iter().enumerate() {
        assert_eq!(one.pixels.len(), one.width * one.height * 4);
        for (second, other) in drawn.iter().enumerate().skip(first + 1) {
            assert!(one.pixels != other.pixels, "{:?} looks like {:?}", STYLES[first], STYLES[second]);
        }
    }
}

#[test]
fn plain_text_and_empty_text_have_no_picture() {
    assert!(!is_styled(&kind("A", TextStyle::Plain)));
    assert!(is_styled(&kind("A", TextStyle::Neon)));
    assert!(draw(TextStyle::Plain, &words("A", 60, 0), 400, 200).is_none());
    assert!(draw(TextStyle::Neon, &words("  \n ", 60, 0), 400, 200).is_none());
    assert!(draw(TextStyle::Neon, &words("A", 60, 0), 0, 200).is_none());
}

#[test]
fn an_effect_reaches_past_the_box_and_fades_out_instead_of_being_cut() {
    for style in STYLES {
        let picture = draw(style, &words("HHH", 100, 0xffffff), 190, 100).unwrap();
        let alpha = |x: usize, y: usize| picture.pixels[(y * picture.width + x) * 4 + 3];
        let soft = matches!(style, TextStyle::Neon | TextStyle::Shadow | TextStyle::Hand | TextStyle::Gradient);
        if soft {
            let rim = (0..picture.width)
                .flat_map(|x| [alpha(x, 0), alpha(x, picture.height - 1)])
                .chain((0..picture.height).flat_map(|y| [alpha(0, y), alpha(picture.width - 1, y)]))
                .max()
                .unwrap();
            assert!(rim < 12, "{style:?} ends in a hard edge of {rim}");
        }
    }

    let neon = draw(TextStyle::Neon, &words("HHH", 100, 0xffffff), 190, 100).unwrap();
    assert!(neon.left < 0 && neon.top < 0, "the glow stopped at the box");
    assert!(neon.left + neon.width as i64 > 190 && neon.top + neon.height as i64 > 100);
}

#[test]
fn an_effect_grows_with_the_letters() {
    for style in STYLES {
        let small = draw(style, &words("Hey", 50, 0xff3b30), 1000, 500).unwrap();
        let large = draw(style, &words("Hey", 200, 0xff3b30), 4000, 2000).unwrap();
        for (small, large) in [(small.width, large.width), (small.height, large.height)] {
            let ratio = large as f64 / small as f64;
            assert!((3.8..4.2).contains(&ratio), "{style:?} grew {ratio:.2} times instead of 4");
        }
    }
}

#[test]
fn the_chosen_colour_changes_every_style() {
    for style in STYLES {
        let red = draw(style, &words("Hey", 50, 0xff3b30), 400, 200).unwrap();
        let blue = draw(style, &words("Hey", 50, 0x0a84ff), 400, 200).unwrap();
        assert!(red.pixels != blue.pixels, "{style:?} ignores the colour");
    }
}

#[test]
fn the_second_colour_stands_out_from_the_first() {
    assert_eq!(shade(0xffffff, Shade::Contrast), 0x101014);
    assert_eq!(shade(0xffcc00, Shade::Contrast), 0x101014);
    assert_eq!(shade(0x000000, Shade::Contrast), 0xffffff);
    assert_eq!(shade(0xff3b30, Shade::Contrast), 0xffffff);
    assert_eq!(shade(0xff0000, Shade::Turned), 0xffd500);
    for colour in [0x000000, 0xffffff, 0x808080, 0x34c759] {
        assert_ne!(shade(colour, Shade::Deep), colour);
        assert_ne!(shade(colour, Shade::Turned), colour);
    }
}

#[test]
fn the_letters_of_the_launcher_languages_are_all_there() {
    let small = font(Typeface::Small).unwrap();
    for face in [Typeface::Bold, Typeface::Hand, Typeface::Pixel, Typeface::Retro] {
        use ab_glyph::Font;
        let own = font(face).unwrap();
        for letter in "ABCxyz0189!?.,:;-+()äöüÄÖÜßàâçéèêëîïôùûñáíóúãõìòąćęłńśźżĄĆĘŁŃŚŹŻğışİŞĞабвгдежзийклмнопрстуфхцчшщъыьэюяёАБВГДЕЖЗИЙКЛМНОПРСТУФХЦЧШЩЪЫЬЭЮЯЁ€„“".chars() {
            assert_ne!(own.glyph_id(letter).0, 0, "{face:?} has no {letter}");
        }
        for letter in "₺ẞș".chars() {
            assert!(own.glyph_id(letter).0 != 0 || small.glyph_id(letter).0 != 0, "{letter} has no stand-in");
        }
    }
}

#[test]
fn styled_text_keeps_its_alignment() {
    let at = |align, vertical| {
        let words = Wording { align, vertical, ..words("HI", 40, 0xffffff) };
        let picture = draw(TextStyle::Outline, &words, 600, 400).unwrap();
        (picture.left, picture.top)
    };
    let (left, top) = at(TextAlign::Left, TextVertical::Top);
    let (middle, centre) = at(TextAlign::Center, TextVertical::Center);
    let (right, bottom) = at(TextAlign::Right, TextVertical::Bottom);
    assert!(left < 10 && middle > 200 && right > 500, "{left} {middle} {right}");
    assert!(top < 20 && centre > 150 && bottom > 350, "{top} {centre} {bottom}");
}

#[test]
fn a_kept_style_draws_the_same_frame_after_frame_on_every_plane() {
    let (width, height, stride) = (161, 91, 176);
    let rect = Rect { left: 31, top: 23, width: 99, height: 41 };
    for style in STYLES {
        let kind = kind("CLIP", style);
        let mut kept = Stamps::default();
        for value in [20u8, 200] {
            for channel in [Channel::Luma, Channel::Blue, Channel::Red] {
                let size = if channel == Channel::Luma { (width, height) } else { (81, 46) };
                let mut first = vec![value; stride * size.1];
                let mut second = first.clone();
                paint(&mut kept, &mut first, stride, size, channel, rect, &kind);
                paint(&mut Stamps::default(), &mut second, stride, size, channel, rect, &kind);
                assert_eq!(first, second, "{style:?} drifted");
                assert!(first.iter().any(|v| *v != value), "{style:?} drew nothing on {channel:?}");
                for row in first.chunks_exact(stride) {
                    assert!(row[size.0..].iter().all(|v| *v == value), "{style:?} wrote into the padding");
                }
            }
        }
    }
}

#[test]
fn a_style_running_over_the_frame_edge_is_cut_there() {
    let (width, height) = (120, 60);
    for style in STYLES {
        for rect in [
            Rect { left: 0, top: 0, width: 60, height: 20 },
            Rect { left: 61, top: 39, width: 59, height: 21 },
            Rect { left: 119, top: 59, width: 1, height: 1 },
        ] {
            let chroma = halve(rect, 60, 30);
            assert!(chroma.width > 0);
            let mut luma = vec![90u8; width * height];
            let mut blue = vec![128u8; 60 * 30];
            let mut stamps = Stamps::default();
            paint(&mut stamps, &mut luma, width, (width, height), Channel::Luma, rect, &kind("GG", style));
            paint(&mut stamps, &mut blue, 60, (60, 30), Channel::Blue, rect, &kind("GG", style));
            assert!(rect.width == 1 || luma.iter().any(|v| *v != 90), "{style:?} vanished at {rect:?}");
        }
    }
}

#[test]
fn colour_and_brightness_of_a_style_line_up() {
    let rect = Rect { left: 21, top: 15, width: 101, height: 51 };
    let kind = kind("GG", TextStyle::Box);
    let mut stamps = Stamps::default();
    let mut luma = vec![235u8; 160 * 90];
    let mut blue = vec![20u8; 80 * 45];
    paint(&mut stamps, &mut luma, 160, (160, 90), Channel::Luma, rect, &kind);
    paint(&mut stamps, &mut blue, 80, (80, 45), Channel::Blue, rect, &kind);
    let left = |data: &[u8], width: usize, plain: u8| {
        data.chunks_exact(width).filter_map(|row| row.iter().position(|v| *v != plain)).min().unwrap()
    };
    assert_eq!(left(&luma, 160, 235) / 2, left(&blue, 80, 20));
}

fn emoji(name: &str, text: &str, colour: [u8; 4]) -> Emoji {
    let image = std::env::temp_dir().join(format!("nrc-emoji-{}-{name}.png", std::process::id()));
    let mut encoder = png::Encoder::new(std::fs::File::create(&image).unwrap(), 180, 180);
    encoder.set_color(png::ColorType::Rgba);
    encoder.write_header().unwrap().write_image_data(&colour.repeat(180 * 180)).unwrap();
    Emoji { text: text.into(), image }
}

fn columns_of(picture: &Picture, colour: [u8; 3]) -> Vec<i64> {
    (0..picture.width)
        .filter(|x| {
            (0..picture.height).any(|y| {
                let at = (y * picture.width + x) * 4;
                picture.pixels[at + 3] == 255 && picture.pixels[at..at + 3] == colour
            })
        })
        .map(|x| x as i64 + picture.left)
        .collect()
}

#[test]
fn an_emoji_keeps_its_own_colour_and_takes_one_letter_of_room() {
    let emojis = [emoji("red", "\u{1f525}", [255, 0, 0, 255]), emoji("blue", "\u{1f480}", [0, 0, 255, 255])];
    for style in STYLES.into_iter().chain([TextStyle::Plain]) {
        let mut text = words("\u{1f525}\u{1f480}", 100, 0xffcc00);
        text.emojis = &emojis;
        let picture = draw(style, &text, 400, 200).unwrap();
        let (red, blue) = (columns_of(&picture, [255, 0, 0]), columns_of(&picture, [0, 0, 255]));
        assert_eq!((red[0], red[red.len() - 1]), (105, 194), "{style:?}");
        assert_eq!((blue[0], blue[blue.len() - 1]), (205, 294), "{style:?}");
    }
    for emoji in emojis {
        std::fs::remove_file(emoji.image).unwrap();
    }
}

#[test]
fn the_longest_emoji_wins_and_a_missing_picture_only_leaves_a_gap() {
    let short = emoji("short", "\u{1f44d}", [255, 0, 0, 255]);
    let long = emoji("long", "\u{1f44d}\u{1f3fd}", [0, 0, 255, 255]);
    let emojis = [short.clone(), long.clone()];
    let mut text = words("\u{1f44d}\u{1f3fd}", 100, 0xffffff);
    text.emojis = &emojis;
    let picture = draw(TextStyle::Plain, &text, 400, 200).unwrap();
    assert!(columns_of(&picture, [255, 0, 0]).is_empty());
    assert_eq!(columns_of(&picture, [0, 0, 255]).len(), 90);

    let gone = [Emoji { text: "\u{1f44d}".into(), image: "/nowhere/nrc.png".into() }];
    let mut text = words("A\u{1f44d}", 100, 0xffffff);
    text.emojis = &gone;
    assert!(draw(TextStyle::Plain, &text, 400, 200).is_some());
    std::fs::remove_file(short.image).unwrap();
    std::fs::remove_file(long.image).unwrap();
}

#[test]
fn plain_text_with_an_emoji_stays_inside_its_box() {
    let emojis = [emoji("box", "\u{1f525}", [255, 0, 0, 255])];
    let mut text = words("\u{1f525}\u{1f525}\u{1f525}", 100, 0xffffff);
    text.emojis = &emojis;
    let picture = draw(TextStyle::Plain, &text, 60, 40).unwrap();
    assert!(picture.left >= 0 && picture.left + picture.width as i64 <= 60);
    assert!(picture.top >= 0 && picture.top + picture.height as i64 <= 40);
    let OverlayKind::Text { content, size, colour, align, vertical, style, .. } = kind("A", TextStyle::Plain) else {
        unreachable!()
    };
    assert!(is_styled(&OverlayKind::Text { content, size, colour, align, vertical, style, emojis: emojis.to_vec() }));
    std::fs::remove_file(&emojis[0].image).unwrap();
}
