#![cfg(any(windows, target_os = "linux"))]

use norisk_capture::look::{chance, grain, level, shades, shake, split, tear, tone, torn, Rows, GRAIN_SIDE};
use norisk_capture::zoom::Window;
use norisk_ipc::{EffectKind, EffectSpan};

fn effect(kind: EffectKind, strength: f64) -> EffectSpan {
    EffectSpan { start_seconds: 2.0, end_seconds: 6.0, kind, strength }
}

const KINDS: [EffectKind; 9] = [
    EffectKind::Shake,
    EffectKind::Flash,
    EffectKind::Mono,
    EffectKind::Vivid,
    EffectKind::Warm,
    EffectKind::Cold,
    EffectKind::Vignette,
    EffectKind::Glitch,
    EffectKind::Film,
];

#[test]
fn outside_its_stretch_an_effect_does_nothing() {
    for kind in KINDS {
        for seconds in [0.0, 1.999, 6.0, 9.0, f64::NAN] {
            let effects = [effect(kind, 1.0)];
            assert_eq!(level(&effects[0], seconds), 0.0, "{kind:?} at {seconds}");
            assert!(tone(&effects, seconds).is_none());
            assert!(shake(&effects, seconds).is_none());
            assert!(tear(&effects, seconds).is_none());
        }
        assert_eq!(level(&effect(kind, f64::NAN), 4.0), 0.0);
    }
}

#[test]
fn an_effect_comes_and_goes_softly_and_a_flash_only_fades() {
    let warm = effect(EffectKind::Warm, 0.5);
    assert_eq!(level(&warm, 4.0), 0.5);
    assert!((level(&warm, 2.1) - 0.25).abs() < 1e-9);
    assert!((level(&warm, 5.9) - 0.25).abs() < 1e-9);
    let flash = effect(EffectKind::Flash, 1.0);
    assert_eq!(level(&flash, 2.0), 1.0);
    assert_eq!(level(&flash, 4.0), 0.25);
}

#[test]
fn black_and_white_takes_every_colour_and_keeps_the_brightness() {
    let tone = tone(&[effect(EffectKind::Mono, 1.0)], 4.0).unwrap();
    for value in 16..=235u8 {
        assert_eq!(tone.map(0, value), value);
        assert_eq!((tone.map(1, value), tone.map(2, value)), (128, 128));
    }
}

#[test]
fn colours_never_leave_what_a_video_can_show() {
    for kind in KINDS {
        let Some(tone) = tone(&[effect(kind, 1.0)], 4.0) else {
            continue;
        };
        for value in 0..=255u8 {
            assert!((16..=235).contains(&tone.map(0, value)), "{kind:?} {value}");
            assert!((16..=240).contains(&tone.map(1, value)), "{kind:?} {value}");
        }
    }
    let red = |kind| tone(&[effect(kind, 1.0)], 4.0).unwrap().map(2, 128);
    assert!(red(EffectKind::Warm) > 128 && red(EffectKind::Cold) < 128);
}

#[test]
fn a_shake_moves_every_frame_but_never_past_the_edge() {
    let mut last = None;
    for step in 0..=240 {
        let seconds = 2.0 + f64::from(step) / 60.0;
        let Some(Window { left, top, size }) = shake(&[effect(EffectKind::Shake, 1.0)], seconds) else {
            continue;
        };
        assert!(left >= 0.0 && left + size <= 1.0 + 1e-9, "{seconds}: {left} {size}");
        assert!(top >= 0.0 && top + size <= 1.0 + 1e-9, "{seconds}: {top} {size}");
        assert_ne!(last.replace((left, top)), Some((left, top)));
    }
    assert!(last.is_some());
}

#[test]
fn a_shake_inside_a_zoom_stays_inside_that_zoom() {
    let zoomed = Window { left: 0.5, top: 0.25, size: 0.5 };
    let inner = Window { left: 0.1, top: 0.0, size: 0.8 };
    let both = inner.within(Some(zoomed));
    assert!((both.left - 0.55).abs() < 1e-9 && both.top == 0.25 && (both.size - 0.4).abs() < 1e-9);
    assert_eq!(inner.within(None), inner);
}

#[test]
fn chance_gives_the_numbers_the_preview_expects() {
    let numbers = [chance(0, 1), chance(7, 3), chance(123_456, 77)].map(|value| (value * 1e6).round());
    assert_eq!(numbers, [768275.0, 622061.0, 181369.0]);
}

#[test]
fn a_torn_picture_loses_no_pixel() {
    let row: Vec<u8> = (0..10).collect();
    for shift in [-23, -3, 0, 4, 10, 15] {
        let mut into = vec![0u8; 10];
        torn(&row, &mut into, shift);
        let mut sorted = into.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, row);
        assert_eq!(into[shift.rem_euclid(10) as usize], 0);
    }
}

#[test]
fn splitting_leaves_grey_alone_where_nothing_changes_and_colours_the_edges() {
    let luma: Vec<u8> = (0..32).map(|at| if at < 16 { 40 } else { 200 }).collect();
    let grey = [128u8; 16];
    let rows = Rows { luma: [&luma, &luma], blue: &grey, red: &grey };
    let (mut first, mut second) = (vec![0u8; 32], vec![0u8; 32]);
    let (mut blue, mut red) = (vec![0u8; 16], vec![0u8; 16]);
    split(&rows, [&mut first, &mut second], &mut blue, &mut red, 4);
    assert_eq!(first, second);
    assert_eq!((first[8], first[24], blue[4], red[4]), (40, 200, 128, 128));
    assert!(red[8] < 100, "the red part has to arrive later");
    assert!(blue[7] > 160, "the blue part has to arrive sooner");
}

#[test]
fn the_edges_get_dark_and_the_middle_stays_as_it_is() {
    let shades = shades(160, 90, (0.0, 0.0, 1.0, 1.0));
    assert_eq!(shades[45 * 160 + 80], 0);
    assert!(shades[0] > 245 && shades[159] == shades[0]);
    let cropped = norisk_capture::look::shades(160, 90, (0.25, 0.0, 0.5, 1.0));
    assert_eq!(cropped[45 * 160 + 80], 0);
    assert!(cropped[40] > 245);
}

#[test]
fn grain_is_the_same_every_time_and_evens_out() {
    let grain = grain();
    assert_eq!(grain.len(), GRAIN_SIDE * GRAIN_SIDE);
    assert_eq!(grain, norisk_capture::look::grain());
    let sum: i64 = grain.iter().map(|speck| i64::from(*speck)).sum();
    assert!((sum as f64 / grain.len() as f64).abs() < 2.0);
}
