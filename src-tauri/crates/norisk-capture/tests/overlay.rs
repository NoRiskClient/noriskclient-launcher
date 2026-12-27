#![cfg(any(windows, target_os = "linux"))]

use norisk_capture::overlay::*;
use norisk_ipc::ClipOverlay;
use norisk_ipc::Corner;
use norisk_ipc::OverlayKind;
use norisk_ipc::TextAlign;
use norisk_ipc::TextVertical;

const NEUTRAL: u8 = 128;

fn overlay(left: f32, top: f32, width: f32, height: f32) -> ClipOverlay {
    ClipOverlay {
        kind: OverlayKind::Blur { strength: 8 },
        left,
        top,
        width,
        height,
        start_seconds: 1.0,
        end_seconds: 3.0,
    }
}

fn checkerboard(width: usize, height: usize) -> Vec<u8> {
    (0..width * height)
        .map(|i| if (i / 4 + i / (width * 4)) % 2 == 0 { 20 } else { 235 })
        .collect()
}

fn spread(data: &[u8], stride: usize, rect: Rect) -> f64 {
    let mut values = Vec::new();
    for y in rect.top..rect.top + rect.height {
        for x in rect.left..rect.left + rect.width {
            values.push(data[y * stride + x] as f64);
        }
    }
    let mean = values.iter().sum::<f64>() / values.len() as f64;
    (values.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / values.len() as f64).sqrt()
}

#[test]
fn an_overlay_only_covers_its_own_stretch_of_time() {
    let one = overlay(0.0, 0.0, 1.0, 1.0);
    assert!(!covers(&one, 0.99));
    assert!(covers(&one, 1.0));
    assert!(covers(&one, 2.5));
    assert!(!covers(&one, 3.0), "the end is exclusive");
    assert!(!covers(&one, 9.0));
}

#[test]
fn a_fraction_of_the_frame_becomes_whole_pixels() {
    let rect = rect_in(&overlay(0.25, 0.5, 0.5, 0.25), 1920, 1080).unwrap();
    assert_eq!(rect.left, 480);
    assert_eq!(rect.top, 540);
    assert_eq!(rect.width, 960);
    assert_eq!(rect.height, 270);
}

#[test]
fn an_overlay_hanging_over_the_edge_is_cut_to_the_frame() {
    let rect = rect_in(&overlay(0.8, 0.8, 0.5, 0.5), 100, 100).unwrap();
    assert_eq!(rect.left, 80);
    assert_eq!(rect.top, 80);
    assert_eq!(rect.left + rect.width, 100);
    assert_eq!(rect.top + rect.height, 100);
}

#[test]
fn an_empty_or_backwards_overlay_is_dropped() {
    assert!(rect_in(&overlay(0.5, 0.5, 0.0, 0.5), 100, 100).is_none());
    assert!(rect_in(&overlay(0.5, 0.5, 0.5, 0.0), 100, 100).is_none());
    assert!(rect_in(&overlay(0.2, 0.2, 0.5, 0.5), 0, 100).is_none());
}

#[test]
fn blurring_flattens_the_detail_it_covers() {
    let (width, height) = (64, 64);
    let mut data = checkerboard(width, height);
    let rect = Rect { left: 16, top: 16, width: 32, height: 32 };

    let before = spread(&data, width, rect);
    let mut plane = Plane { data: &mut data, stride: width, width, height, channel: Channel::Luma };
    Stamps::default().apply(0, &mut plane, rect, &OverlayKind::Blur { strength: 6 });
    let after = spread(&data, width, rect);

    assert!(
        after < before / 4.0,
        "detail survived: {before:.1} before, {after:.1} after",
    );
}

fn blur_the_slow_way(data: &mut [u8], stride: usize, rect: Rect, radius: usize) {
    let mut row = vec![0u8; rect.width];
    let mut column = vec![0u8; rect.height];
    for _ in 0..BLUR_PASSES {
        for y in rect.top..rect.top + rect.height {
            let start = y * stride + rect.left;
            row.copy_from_slice(&data[start..start + rect.width]);
            for x in 0..rect.width {
                let from = x.saturating_sub(radius);
                let to = (x + radius + 1).min(rect.width);
                let sum: u32 = row[from..to].iter().map(|v| *v as u32).sum();
                data[start + x] = (sum / (to - from) as u32) as u8;
            }
        }
        for x in rect.left..rect.left + rect.width {
            for (index, slot) in column.iter_mut().enumerate() {
                *slot = data[(rect.top + index) * stride + x];
            }
            for y in 0..rect.height {
                let from = y.saturating_sub(radius);
                let to = (y + radius + 1).min(rect.height);
                let sum: u32 = column[from..to].iter().map(|v| *v as u32).sum();
                data[(rect.top + y) * stride + x] = (sum / (to - from) as u32) as u8;
            }
        }
    }
}

#[test]
fn the_running_sum_blur_matches_the_straightforward_one_pixel_for_pixel() {
    let (width, height, stride) = (57, 41, 64);
    let mut seed = 0x9E37_79B9_7F4A_7C15u64;
    let noise: Vec<u8> = (0..stride * height)
        .map(|_| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed >> 56) as u8
        })
        .collect();

    for strength in [1, 2, 5, 12, 30, 64] {
        for rect in [
            Rect { left: 0, top: 0, width, height },
            Rect { left: 3, top: 7, width: 20, height: 9 },
            Rect { left: 50, top: 30, width: 7, height: 11 },
        ] {
            let mut fast = noise.clone();
            let mut plane = Plane {
                data: &mut fast,
                stride,
                width,
                height,
                channel: Channel::Luma,
            };
            Stamps::default().apply(0, &mut plane, rect, &OverlayKind::Blur { strength });

            let mut slow = noise.clone();
            blur_the_slow_way(&mut slow, stride, rect, strength as usize);

            assert_eq!(fast, slow, "strength {strength}, {rect:?} came out different");
        }
    }
}

#[test]
fn a_kept_stamp_draws_exactly_what_a_fresh_one_draws_frame_after_frame() {
    let (width, height) = (96, 64);
    let rect = Rect { left: 10, top: 8, width: 70, height: 40 };
    let kinds = [
        OverlayKind::Box { colour: 0xff3b30 },
        OverlayKind::Arrow { colour: 0x0a84ff, thickness: 4, towards: Corner::TopRight },
        OverlayKind::Text { content: "CLIP".into(), size: 28, colour: 0xffcc00, align: Default::default(), vertical: Default::default(), style: Default::default(), emojis: vec![] },
    ];

    for kind in kinds {
        let mut stamps = Stamps::default();
        for frame in 0..4u64 {
            let mut seed = 0x2545_F491_4F6C_DD1D ^ (frame + 1);
            let picture: Vec<u8> = (0..width * height)
                .map(|_| {
                    seed ^= seed << 13;
                    seed ^= seed >> 7;
                    seed ^= seed << 17;
                    (seed >> 56) as u8
                })
                .collect();

            let mut kept = picture.clone();
            let mut plane = Plane {
                data: &mut kept,
                stride: width,
                width,
                height,
                channel: Channel::Luma,
            };
            stamps.apply(0, &mut plane, rect, &kind);

            let mut fresh = picture.clone();
            let mut plane = Plane {
                data: &mut fresh,
                stride: width,
                width,
                height,
                channel: Channel::Luma,
            };
            Stamps::default().apply(0, &mut plane, rect, &kind);

            assert_eq!(kept, fresh, "{kind:?} drifted on frame {frame}");
        }
    }
}

#[test]
fn blurring_leaves_everything_outside_the_rectangle_alone() {
    let (width, height) = (64, 64);
    let original = checkerboard(width, height);
    let mut data = original.clone();
    let rect = Rect { left: 16, top: 16, width: 32, height: 32 };

    let mut plane = Plane { data: &mut data, stride: width, width, height, channel: Channel::Luma };
    Stamps::default().apply(0, &mut plane, rect, &OverlayKind::Blur { strength: 6 });

    for y in 0..height {
        for x in 0..width {
            let inside = x >= rect.left
                && x < rect.left + rect.width
                && y >= rect.top
                && y < rect.top + rect.height;
            if !inside {
                assert_eq!(
                    data[y * width + x],
                    original[y * width + x],
                    "pixel {x},{y} outside the rectangle changed",
                );
            }
        }
    }
}

#[test]
fn blurring_reads_rows_at_the_stride_not_the_width() {
    let (width, height, stride) = (32, 32, 48);
    let mut data = vec![7u8; stride * height];
    for y in 0..height {
        for x in 0..width {
            data[y * stride + x] = if x % 2 == 0 { 0 } else { 255 };
        }
    }

    let rect = Rect { left: 4, top: 4, width: 16, height: 16 };
    let mut plane = Plane { data: &mut data, stride, width, height, channel: Channel::Luma };
    Stamps::default().apply(0, &mut plane, rect, &OverlayKind::Blur { strength: 4 });

    for y in 0..height {
        for x in width..stride {
            assert_eq!(data[y * stride + x], 7, "padding at {x},{y} was touched");
        }
    }
}

#[test]
fn a_blurred_average_stays_inside_the_range_it_came_from() {
    let (width, height) = (32, 32);
    let mut data = vec![0u8; width * height];
    for value in data.iter_mut() {
        *value = 200;
    }
    let rect = Rect { left: 0, top: 0, width, height };

    let mut plane = Plane { data: &mut data, stride: width, width, height, channel: Channel::Luma };
    Stamps::default().apply(0, &mut plane, rect, &OverlayKind::Blur { strength: 10 });

    assert!(data.iter().all(|v| *v == 200), "a flat area changed value");
}

#[test]
fn a_box_paints_its_rectangle_flat_and_nothing_else() {
    let (width, height) = (32, 32);
    let original = checkerboard(width, height);
    let mut data = original.clone();
    let rect = Rect { left: 8, top: 8, width: 10, height: 6 };

    let mut plane = Plane { data: &mut data, stride: width, width, height, channel: Channel::Luma };
    Stamps::default().apply(0, &mut plane, rect, &OverlayKind::Box { colour: 0x000000 });

    for y in rect.top..rect.top + rect.height {
        for x in rect.left..rect.left + rect.width {
            assert_eq!(data[y * width + x], 16, "pixel {x},{y} was not filled");
        }
    }
    assert_eq!(data[0], original[0], "a pixel outside the box changed");
    assert_eq!(data[width * 31 + 31], original[width * 31 + 31]);
}

#[test]
fn a_box_stays_inside_a_padded_plane() {
    let (width, height, stride) = (16, 16, 24);
    let mut data = vec![9u8; stride * height];
    let rect = Rect { left: 2, top: 2, width: 12, height: 12 };

    let mut plane = Plane { data: &mut data, stride, width, height, channel: Channel::Luma };
    Stamps::default().apply(0, &mut plane, rect, &OverlayKind::Box { colour: 0x646464 });

    for y in 0..height {
        for x in width..stride {
            assert_eq!(data[y * stride + x], 9, "padding at {x},{y} was filled");
        }
    }
}

#[test]
fn an_arrow_never_writes_outside_its_rectangle() {
    let (width, height) = (40, 40);
    let original = vec![5u8; width * height];
    let mut data = original.clone();
    let rect = Rect { left: 10, top: 10, width: 20, height: 20 };

    let mut plane = Plane { data: &mut data, stride: width, width, height, channel: Channel::Luma };
    Stamps::default().apply(
        0,
        &mut plane,
        rect,
        &OverlayKind::Arrow { colour: 0xc8c8c8, thickness: 5, towards: Corner::TopLeft },
    );

    for y in 0..height {
        for x in 0..width {
            let inside = x >= rect.left
                && x < rect.left + rect.width
                && y >= rect.top
                && y < rect.top + rect.height;
            if !inside {
                assert_eq!(data[y * width + x], 5, "pixel {x},{y} outside was written");
            }
        }
    }
}

#[test]
fn a_box_on_a_colour_plane_goes_neutral_instead_of_tinting() {
    let (width, height) = (16, 16);
    let mut data = vec![90u8; width * height];
    let rect = Rect { left: 0, top: 0, width, height };

    let mut plane = Plane {
        data: &mut data,
        stride: width,
        width,
        height,
        channel: Channel::Blue,
    };
    Stamps::default().apply(0, &mut plane, rect, &OverlayKind::Box { colour: 0x000000 });

    let (_, blue, _) = to_yuv(0x000000);
    assert_eq!(blue, NEUTRAL, "black should carry no colour");
    assert!(
        data.iter().all(|v| *v == blue),
        "a black box did not land on the neutral colour value",
    );
}

#[test]
fn an_arrow_on_a_colour_plane_goes_neutral_too() {
    let (width, height) = (24, 24);
    let mut data = vec![90u8; width * height];
    let rect = Rect { left: 0, top: 0, width, height };

    let mut plane = Plane {
        data: &mut data,
        stride: width,
        width,
        height,
        channel: Channel::Blue,
    };
    Stamps::default().apply(
        0,
        &mut plane,
        rect,
        &OverlayKind::Arrow { colour: 0xffffff, thickness: 3, towards: Corner::BottomRight },
    );

    let (_, blue, _) = to_yuv(0xffffff);
    assert!(
        data.iter().all(|v| (90.min(blue)..=90.max(blue)).contains(v)),
        "the arrow wrote something other than a blend towards its own colour",
    );
    assert!(data.iter().any(|v| *v == blue), "the arrow drew nothing");
}

#[test]
fn text_marks_the_picture_and_stays_in_its_box() {
    let (width, height) = (200, 80);
    let original = vec![40u8; width * height];
    let mut data = original.clone();
    let rect = Rect { left: 10, top: 10, width: 150, height: 50 };

    let mut plane = Plane {
        data: &mut data,
        stride: width,
        width,
        height,
        channel: Channel::Luma,
    };
    Stamps::default().apply(
        0,
        &mut plane,
        rect,
        &OverlayKind::Text { content: "HALLO".into(), size: 32, colour: 0xffffff, align: Default::default(), vertical: Default::default(), style: Default::default(), emojis: vec![] },
    );

    let changed = data.iter().zip(&original).filter(|(a, b)| a != b).count();
    assert!(changed > 50, "text drew almost nothing ({changed} pixels)");

    for y in 0..height {
        for x in 0..width {
            let inside = x >= rect.left
                && x < rect.left + rect.width
                && y >= rect.top
                && y < rect.top + rect.height;
            if !inside {
                assert_eq!(
                    data[y * width + x],
                    original[y * width + x],
                    "text spilled outside its box at {x},{y}",
                );
            }
        }
    }
}

#[test]
fn empty_text_changes_nothing() {
    let (width, height) = (64, 32);
    let original = vec![40u8; width * height];
    let mut data = original.clone();

    let mut plane = Plane {
        data: &mut data,
        stride: width,
        width,
        height,
        channel: Channel::Luma,
    };
    Stamps::default().apply(
        0,
        &mut plane,
        Rect { left: 0, top: 0, width, height },
        &OverlayKind::Text { content: "   ".into(), size: 20, colour: 0xffffff, align: Default::default(), vertical: Default::default(), style: Default::default(), emojis: vec![] },
    );

    assert_eq!(data, original);
}

#[test]
fn the_bundled_font_can_actually_be_read() {
    assert!(
        PARSED
            .get_or_init(|| ab_glyph::FontRef::try_from_slice(FONT).ok())
            .is_some(),
        "the font shipped with the engine did not parse",
    );
}

#[test]
fn a_halved_rectangle_stays_inside_the_chroma_plane() {
    let chroma = halve(Rect { left: 1910, top: 1070, width: 11, height: 11 }, 960, 540);
    assert_eq!(chroma.left + chroma.width, 960);
    assert_eq!(chroma.top + chroma.height, 540);

    let outside = halve(Rect { left: 4000, top: 4000, width: 8, height: 8 }, 960, 540);
    assert_eq!((outside.width, outside.height), (0, 0));
}

#[test]
fn a_rectangle_reaching_past_the_plane_is_cut_to_it_instead_of_panicking() {
    let (width, height) = (32, 32);
    let mut data = checkerboard(width, height);
    let rect = Rect { left: 24, top: 24, width: 99, height: 99 };

    let mut plane = Plane { data: &mut data, stride: width, width, height, channel: Channel::Luma };
    Stamps::default().apply(0, &mut plane, rect, &OverlayKind::Blur { strength: 4 });

    assert_eq!(data.len(), width * height);
}

#[test]
fn a_rectangle_wholly_outside_the_plane_does_nothing() {
    let (width, height) = (32, 32);
    let original = checkerboard(width, height);
    let mut data = original.clone();
    let rect = Rect { left: 40, top: 40, width: 8, height: 8 };

    let mut plane = Plane { data: &mut data, stride: width, width, height, channel: Channel::Luma };
    Stamps::default().apply(0, &mut plane, rect, &OverlayKind::Blur { strength: 4 });

    assert_eq!(data, original);
}

#[test]
fn a_thin_rectangle_never_halves_away_to_nothing() {
    let chroma = halve(Rect { left: 0, top: 0, width: 1, height: 1 }, 10, 10);
    assert!(chroma.width >= 1 && chroma.height >= 1);
}

fn ink_by_half(towards: Corner) -> (usize, usize, usize, usize) {
    let (width, height) = (120, 120);
    let mut alpha = vec![0u8; width * height];
    arrow(&mut alpha, width, height, 6.0, towards);
    let inked = |x: usize, y: usize| alpha[y * width + x] > 0;
    let left = (0..height).map(|y| (0..width / 2).filter(|&x| inked(x, y)).count()).sum();
    let right = (0..height).map(|y| (width / 2..width).filter(|&x| inked(x, y)).count()).sum();
    let top = (0..height / 2).map(|y| (0..width).filter(|&x| inked(x, y)).count()).sum();
    let bottom = (height / 2..height).map(|y| (0..width).filter(|&x| inked(x, y)).count()).sum();
    (left, right, top, bottom)
}

#[test]
fn a_straight_arrow_carries_its_head_on_the_side_it_points_to() {
    let (left, right, top, bottom) = ink_by_half(Corner::Right);
    assert!(right > left, "a right arrow is heavier on the left ({left} vs {right})");
    assert!(top.abs_diff(bottom) * 10 < top + bottom, "a right arrow is not level ({top} vs {bottom})");

    let (left, right, _, _) = ink_by_half(Corner::Left);
    assert!(left > right, "a left arrow is heavier on the right ({left} vs {right})");

    let (left, right, top, bottom) = ink_by_half(Corner::Top);
    assert!(top > bottom, "an up arrow is heavier at the bottom ({top} vs {bottom})");
    assert!(left.abs_diff(right) * 10 < left + right, "an up arrow is not upright ({left} vs {right})");

    let (_, _, top, bottom) = ink_by_half(Corner::Bottom);
    assert!(bottom > top, "a down arrow is heavier at the top ({top} vs {bottom})");
}

fn stamped_text(width: usize, height: usize, align: TextAlign, vertical: TextVertical) -> Vec<u8> {
    let mut data = vec![0u8; width * height];
    let mut plane = Plane {
        data: &mut data,
        stride: width,
        width,
        height,
        channel: Channel::Luma,
    };
    let rect = Rect { left: 0, top: 0, width, height };
    Stamps::default().apply(
        0,
        &mut plane,
        rect,
        &OverlayKind::Text {
            content: "HI".into(),
            size: 24,
            colour: 0xffffff,
            align,
            vertical,
            style: Default::default(),
            emojis: Vec::new(),
        },
    );
    data
}

fn inked_rows(vertical: TextVertical) -> (usize, usize) {
    let (width, height) = (120, 160);
    let data = stamped_text(width, height, TextAlign::Center, vertical);
    let inked: Vec<usize> = (0..height)
        .filter(|&y| (0..width).any(|x| data[y * width + x] != 0))
        .collect();
    (inked[0], height - 1 - inked[inked.len() - 1])
}

#[test]
fn text_sits_at_the_height_it_was_placed() {
    let (above, below) = inked_rows(TextVertical::Top);
    assert!(above < 12 && below > 100, "top text is not at the top ({above}, {below})");

    let (above, below) = inked_rows(TextVertical::Bottom);
    assert!(below < 12 && above > 100, "bottom text is not at the bottom ({above}, {below})");

    let (above, below) = inked_rows(TextVertical::Center);
    assert!(above.abs_diff(below) < 12, "middle text is off centre ({above}, {below})");
}

fn inked_columns(align: TextAlign) -> (usize, usize) {
    let (width, height) = (240, 60);
    let data = stamped_text(width, height, align, TextVertical::Center);
    let inked: Vec<usize> = (0..width)
        .filter(|&x| (0..height).any(|y| data[y * width + x] != 0))
        .collect();
    (inked[0], width - 1 - inked[inked.len() - 1])
}

#[test]
fn text_sits_where_its_alignment_puts_it() {
    let (left_gap, right_gap) = inked_columns(TextAlign::Left);
    assert!(left_gap < 8 && right_gap > 150, "left text is not at the left ({left_gap}, {right_gap})");

    let (left_gap, right_gap) = inked_columns(TextAlign::Right);
    assert!(right_gap < 8 && left_gap > 150, "right text is not at the right ({left_gap}, {right_gap})");

    let (left_gap, right_gap) = inked_columns(TextAlign::Center);
    assert!(left_gap.abs_diff(right_gap) < 8, "centred text is off centre ({left_gap}, {right_gap})");
}
