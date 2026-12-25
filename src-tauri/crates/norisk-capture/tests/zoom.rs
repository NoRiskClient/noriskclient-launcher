#![cfg(any(windows, target_os = "linux"))]

use norisk_capture::overlay::{Channel, Plane, Rect, Stamps};
use norisk_capture::scale::Scaler;
use norisk_capture::zoom::window;
use norisk_ipc::{OverlayKind, ZoomSpan};

fn zoom(factor: f64, focus: (f64, f64)) -> ZoomSpan {
    ZoomSpan { start_seconds: 2.0, end_seconds: 6.0, factor, focus_x: focus.0, focus_y: focus.1 }
}

#[test]
fn a_zoom_eases_in_holds_and_eases_out() {
    let zooms = [zoom(2.0, (1.0, 0.0))];
    let size = |seconds| window(&zooms, seconds).map_or(1.0, |window| window.size);
    assert_eq!(size(1.9), 1.0);
    assert_eq!(size(2.0), 1.0);
    assert!((size(2.15) - 1.0 / 1.5).abs() < 1e-9);
    assert_eq!(size(2.31), 0.5);
    assert_eq!(size(5.0), 0.5);
    assert!((size(5.85) - 1.0 / 1.5).abs() < 1e-6);
    assert_eq!(size(6.0), 1.0);
    let steps: Vec<f64> = (0..=30).map(|step| size(2.0 + f64::from(step) / 100.0)).collect();
    assert!(steps.windows(2).all(|pair| pair[1] <= pair[0]), "the zoom jumps back");
}

#[test]
fn what_is_shown_never_leaves_the_picture() {
    for focus in [(0.0, 0.0), (1.0, 1.0), (0.3, 0.9), (f64::NAN, 7.0)] {
        for step in 0..=400 {
            let Some(shown) = window(&[zoom(4.0, focus)], 2.0 + f64::from(step) / 100.0) else {
                continue;
            };
            assert!(shown.left >= 0.0 && shown.left + shown.size <= 1.0 + 1e-9, "{shown:?}");
            assert!(shown.top >= 0.0 && shown.top + shown.size <= 1.0 + 1e-9, "{shown:?}");
        }
    }
}

#[test]
fn a_senseless_factor_is_kept_in_bounds() {
    assert!(window(&[zoom(f64::NAN, (0.5, 0.5))], 4.0).is_none());
    assert!(window(&[zoom(0.2, (0.5, 0.5))], 4.0).is_none());
    assert_eq!(window(&[zoom(90.0, (0.5, 0.5))], 4.0).unwrap().size, 0.25);
}

#[test]
fn a_window_over_everything_changes_nothing() {
    let picture: Vec<u8> = (0..64 * 36).map(|index| (index * 7 % 251) as u8).collect();
    let mut same = vec![0u8; picture.len()];
    Scaler::new((64, 36), (64, 36)).run(&picture, 64, &mut same, 64);
    assert_eq!(same, picture);
}

#[test]
fn a_window_enlarges_exactly_the_part_it_names() {
    let mut picture = vec![20u8; 64 * 36];
    for row in 18..36 {
        picture[row * 64 + 32..row * 64 + 64].fill(200);
    }
    let mut shown = vec![0u8; picture.len()];
    Scaler::window((64, 36), (64, 36), (32.0, 18.0), (32.0, 18.0)).run(&picture, 64, &mut shown, 64);
    assert!(shown[3 * 64 + 3..].iter().enumerate().all(|(at, value)| (at + 3) % 64 < 3 || *value == 200));
    Scaler::window((64, 36), (64, 36), (0.0, 0.0), (32.0, 18.0)).run(&picture, 64, &mut shown, 64);
    assert!(shown[..60].iter().all(|value| *value == 20));
}

#[test]
fn a_blurred_name_stays_unreadable_when_the_picture_is_zoomed() {
    let (width, height) = (320usize, 180usize);
    let mut picture: Vec<u8> = (0..width * height)
        .map(|index| if (index % width / 2 + index / width / 2) % 2 == 0 { 30 } else { 220 })
        .collect();
    let mut plane = Plane { data: &mut picture, stride: width, width, height, channel: Channel::Luma };
    Stamps::default().apply(
        0,
        &mut plane,
        Rect { left: 100, top: 60, width: 80, height: 40 },
        &OverlayKind::Blur { strength: 12 },
    );

    let mut shown = vec![0u8; width * height];
    Scaler::window((width, height), (width, height), (90.0, 50.0), (320.0 / 3.0, 60.0))
        .run(&picture, width, &mut shown, width);
    let contrast = |columns: std::ops::Range<usize>, rows: std::ops::Range<usize>| {
        let part: Vec<u8> = rows.flat_map(|row| shown[row * width + columns.start..row * width + columns.end].to_vec()).collect();
        part.iter().max().unwrap() - part.iter().min().unwrap()
    };
    assert!(contrast(36..262, 36..144) < 40, "the blurred part still has a contrast of {}", contrast(36..262, 36..144));
    assert!(contrast(0..28, 0..180) > 150);
}

#[test]
#[ignore = "needs a real clip in NRC_TEST_CLIP"]
fn a_zoomed_render_keeps_size_length_and_every_frame() {
    let source = std::path::PathBuf::from(std::env::var("NRC_TEST_CLIP").unwrap());
    let destination = std::env::temp_dir().join("nrc-zoom-render-test.mp4");
    let _ = std::fs::remove_file(&destination);
    let request = norisk_ipc::ExportVerticalRequest {
        source: source.clone(),
        destination: destination.clone(),
        shape: norisk_ipc::ClipShape::Original,
        start_seconds: Some(1.0),
        end_seconds: Some(7.0),
        zooms: vec![zoom(2.0, (1.0, 1.0))],
        ..Default::default()
    };
    let started = std::time::Instant::now();
    norisk_capture::render::render(&request, |_, _| Ok(())).unwrap();
    println!("zoomed render took {:?}", started.elapsed());

    let original = norisk_capture::trim::read(&source).unwrap();
    let written = norisk_capture::trim::read(&destination).unwrap();
    assert_eq!((written.track.width, written.track.height), (original.track.width, original.track.height));
    let frames = 6 * original.track.fps as usize;
    assert!(written.video.len().abs_diff(frames) <= 1, "{} frames, not {frames}", written.video.len());
}
