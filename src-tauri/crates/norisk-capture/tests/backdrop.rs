#![cfg(any(windows, target_os = "linux"))]

use norisk_capture::backdrop::layout;
use norisk_capture::scale::Scaler;

fn scaled(source: &[u8], from: (usize, usize), to: (usize, usize)) -> Vec<u8> {
    let mut out = vec![0; to.0 * to.1];
    Scaler::new(from, to).run(source, from.0, &mut out, to.0);
    out
}

#[test]
fn a_landscape_clip_fills_a_real_portrait_frame() {
    let plan = layout(1920, 1080, (9, 16)).unwrap();
    assert_eq!((plan.width, plan.height), (1080, 1920));
    assert_eq!((plan.inner.width, plan.inner.height), (1080, 606));
    assert_eq!((plan.inner.left, plan.inner.top), (0, 656));
}

#[test]
fn a_portrait_clip_stands_in_the_middle_of_a_wide_frame() {
    let plan = layout(1080, 1920, (21, 9)).unwrap();
    assert_eq!((plan.width, plan.height), (2520, 1080));
    assert_eq!(plan.inner.height, 1080);
    assert!(plan.inner.left > 0 && plan.inner.top == 0);
}

#[test]
fn everything_stays_even_and_inside_for_odd_sizes() {
    for (width, height) in [(1920, 1080), (1366, 768), (2561, 1439), (1080, 1920), (853, 480), (2, 2)] {
        for ratio in [(9, 16), (1, 1), (21, 9)] {
            let Some(plan) = layout(width, height, ratio) else {
                continue;
            };
            assert_eq!((plan.width % 2, plan.height % 2), (0, 0));
            for value in [plan.inner.left, plan.inner.top, plan.inner.width, plan.inner.height] {
                assert_eq!(value % 2, 0, "{width}x{height} in {ratio:?}");
            }
            assert!(plan.inner.left + plan.inner.width <= plan.width as usize);
            assert!(plan.inner.top + plan.inner.height <= plan.height as usize);
            assert!(plan.cover.left + plan.cover.width <= width as usize);
            assert!(plan.cover.top + plan.cover.height <= height as usize);
        }
    }
    assert!(layout(0, 0, (9, 16)).is_none());
}

#[test]
fn a_flat_picture_keeps_its_value_at_any_size() {
    for value in [0u8, 16, 128, 235, 255] {
        for to in [(3, 2), (16, 9), (40, 31), (1, 1)] {
            assert!(scaled(&vec![value; 16 * 9], (16, 9), to).iter().all(|&got| got == value));
        }
    }
}

#[test]
fn the_same_size_changes_nothing() {
    let source: Vec<u8> = (0..=255).collect();
    assert_eq!(scaled(&source, (16, 16), (16, 16)), source);
}

#[test]
fn shrinking_averages_and_growing_blends() {
    let checked: Vec<u8> = (0..64).map(|i| if (i % 8 + i / 8) % 2 == 0 { 0 } else { 200 }).collect();
    assert!(scaled(&checked, (8, 8), (4, 4)).iter().all(|&got| (85..=115).contains(&got)));

    let grown = scaled(&[0, 200], (2, 1), (8, 1));
    assert!(grown.windows(2).all(|pair| pair[0] <= pair[1]), "{grown:?}");
    assert_eq!((grown[0], grown[7]), (0, 200));
}

#[test]
fn rows_are_read_at_the_stride() {
    let source = [10, 10, 99, 99, 10, 10, 99, 99];
    let mut out = vec![7; 6];
    Scaler::new((2, 2), (2, 2)).run(&source, 4, &mut out, 3);
    assert_eq!(out, [10, 10, 7, 10, 10, 7]);
}
