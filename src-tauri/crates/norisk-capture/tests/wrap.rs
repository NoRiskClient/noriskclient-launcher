#![cfg(any(windows, target_os = "linux"))]

use norisk_capture::overlay::{halve, rect_in, Channel, Plane, Rect, Stamps};
use norisk_capture::text_style::{draw, Wording};
use norisk_capture::wrap::rows;
use norisk_ipc::{ClipOverlay, OverlayKind, TextAlign, TextStyle, TextVertical};

const CASES: &str = include_str!("../../../../tests/clips/text-wrap.json");

#[derive(serde::Deserialize)]
struct Case {
    text: String,
    width: f32,
    lines: Vec<String>,
}

#[test]
fn a_full_line_breaks_at_its_last_space() {
    for case in serde_json::from_str::<Vec<Case>>(CASES).unwrap() {
        let letters: Vec<(char, f32)> = case.text.chars().map(|letter| (letter, 1.0)).collect();
        let lines: Vec<String> = rows(&letters, case.width)
            .iter()
            .map(|row| letters[row.start..row.seen].iter().map(|(letter, _)| letter).collect())
            .collect();
        assert_eq!(lines, case.lines, "{:?} at {}", case.text, case.width);
    }
}

fn painted(content: &str, align: TextAlign, vertical: TextVertical, rect: Rect, channel: Channel) -> Vec<u8> {
    let kind = OverlayKind::Text {
        content: content.into(),
        size: 40,
        colour: 0xff3b30,
        align,
        vertical,
        style: TextStyle::Plain,
        emojis: Vec::new(),
    };
    let mut stamps = Stamps::default();
    let mut luma = vec![0u8; 640 * 360];
    let mut plane = Plane { data: &mut luma, stride: 640, width: 640, height: 360, channel: Channel::Luma };
    stamps.apply(0, &mut plane, rect, &kind);
    if channel == Channel::Luma {
        return luma;
    }
    let mut colour = vec![0u8; 320 * 180];
    let mut plane = Plane { data: &mut colour, stride: 320, width: 320, height: 180, channel };
    stamps.apply(0, &mut plane, halve(rect, 320, 180), &kind);
    colour
}

const BOX: Rect = Rect { left: 0, top: 0, width: 250, height: 200 };

#[test]
fn plain_text_moves_the_whole_word_down_and_lets_the_space_hang() {
    for align in [TextAlign::Left, TextAlign::Center, TextAlign::Right] {
        let wrapped = painted("CLUTCH PLAYED", align, TextVertical::Center, BOX, Channel::Luma);
        let broken = painted("CLUTCH\nPLAYED", align, TextVertical::Center, BOX, Channel::Luma);
        assert!(wrapped == broken, "{align:?} text did not break at the space");
    }
}

#[test]
fn styled_text_breaks_at_the_same_place() {
    for style in [TextStyle::Label, TextStyle::Caption, TextStyle::Box] {
        for align in [TextAlign::Left, TextAlign::Center, TextAlign::Right] {
            let picture = |content| {
                let words = Wording { content, size: 40, colour: 0xffcc00, align, vertical: TextVertical::Center, emojis: &[] };
                let picture = draw(style, &words, 200, 200).unwrap();
                (picture.left, picture.top, picture.width, picture.pixels)
            };
            assert!(picture("CLUTCH PLAYED") == picture("CLUTCH\nPLAYED"), "{style:?} {align:?} broke elsewhere");
        }
    }
}

#[test]
fn lines_without_room_are_dropped_after_the_words_have_moved() {
    let low = Rect { height: 80, ..BOX };
    for vertical in [TextVertical::Top, TextVertical::Center, TextVertical::Bottom] {
        let wrapped = painted("CLUTCH PLAYED AGAINST", TextAlign::Left, vertical, low, Channel::Luma);
        let kept = painted("CLUTCH\nPLAYED", TextAlign::Left, vertical, low, Channel::Luma);
        assert!(wrapped == kept, "{vertical:?} text kept other lines");
    }
}

fn inked_rows(data: &[u8], width: usize) -> Vec<bool> {
    data.chunks_exact(width).map(|row| row.iter().any(|value| *value != 0)).collect()
}

#[test]
fn colour_breaks_where_the_brightness_does_at_every_width() {
    for step in 0..120 {
        let overlay = ClipOverlay {
            kind: OverlayKind::Box { colour: 0 },
            left: 0.011 + step as f32 * 0.0007,
            top: 0.0,
            width: 0.3 + step as f32 * 0.0011,
            height: 0.9,
            start_seconds: 0.0,
            end_seconds: 1.0,
        };
        let rect = rect_in(&overlay, 640, 360).unwrap();
        let text = "WHAT A CLUTCH PLAY GG";
        let luma = inked_rows(&painted(text, TextAlign::Left, TextVertical::Top, rect, Channel::Luma), 640);
        let red = inked_rows(&painted(text, TextAlign::Left, TextVertical::Top, rect, Channel::Red), 320);
        let last = |rows: &[bool]| rows.iter().rposition(|inked| *inked).unwrap();
        assert!(last(&luma).abs_diff(last(&red) * 2) <= 3, "colour and brightness wrap apart at {rect:?}");
    }
}
