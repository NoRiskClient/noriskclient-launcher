#![cfg(any(windows, target_os = "linux"))]

use norisk_capture::gif::*;
use ffmpeg_next::ffi as ff;
use norisk_capture::av::TIME_BASE_DEN;

#[test]
fn wide_clips_shrink_to_the_limit_and_keep_their_shape() {
    for (width, height) in [(1920, 1080), (2560, 1440), (3840, 2160), (1080, 1920)] {
        let (fitted_width, fitted_height) = fit(width, height);
        assert_eq!(fitted_width, MAX_WIDTH, "{width}x{height} kept its width");

        let wanted = height as f64 / width as f64;
        let got = fitted_height as f64 / fitted_width as f64;
        assert!(
            (wanted - got).abs() < 0.01,
            "{width}x{height} became {fitted_width}x{fitted_height}, which is a different shape",
        );
    }
}

#[test]
fn narrow_clips_are_left_alone() {
    assert_eq!(fit(320, 240), (320, 240));
    assert_eq!(fit(MAX_WIDTH, 225), (MAX_WIDTH, 225));
}

#[test]
fn a_clip_never_collapses_to_nothing() {
    let (width, height) = fit(4000, 1);
    assert!(width >= 1 && height >= 1, "got {width}x{height}");
}

fn picked(times: &[i64]) -> (Vec<i64>, u32) {
    let mut pacer = Pacer::new(8);
    let mut kept = Vec::new();
    let mut slots = 0;
    for &pts in times {
        let taken = pacer.slots(pts);
        if taken > 0 {
            kept.push(pts);
            slots += taken;
        }
    }
    (kept, slots)
}

#[test]
fn frames_are_picked_by_their_time_so_uneven_spacing_keeps_the_real_speed() {
    let gaps = [1_200i64, 1_700, 1_400, 2_300, 1_500, 900, 1_600, 1_800];
    let times: Vec<i64> = (0..600)
        .scan(0i64, |at, i| {
            let now = *at;
            *at += gaps[i % gaps.len()];
            Some(now)
        })
        .collect();
    let interval = TIME_BASE_DEN as i64 * 8 / 100;

    let (kept, slots) = picked(&times);

    let span = times.last().unwrap() - times.first().unwrap();
    let played = slots as i64 * interval;
    assert!(
        (played - span).abs() <= interval,
        "the GIF plays {played} ticks for {span} ticks of clip",
    );
    assert_eq!(slots as usize, kept.len(), "a clip faster than the GIF never stretches a frame");
}

#[test]
fn a_steady_sixty_fps_clip_keeps_one_frame_per_gif_interval() {
    let step = TIME_BASE_DEN as i64 / 60;
    let times: Vec<i64> = (0..600).map(|i| 1_000 + i * step).collect();
    let interval = TIME_BASE_DEN as i64 * 8 / 100;

    let (kept, slots) = picked(&times);

    assert_eq!(kept[0], 1_000, "the first frame is always kept");
    assert_eq!(slots as usize, kept.len(), "a fast clip never stretches a frame");
    let expected = (times.last().unwrap() - times[0]) / interval + 1;
    assert_eq!(kept.len() as i64, expected);
}

#[test]
fn a_clip_slower_than_the_gif_holds_its_frames_longer_instead_of_speeding_up() {
    let step = TIME_BASE_DEN as i64 / 5;
    let times: Vec<i64> = (0..50).map(|i| i * step).collect();
    let interval = TIME_BASE_DEN as i64 * 8 / 100;

    let (kept, slots) = picked(&times);

    assert_eq!(kept.len(), times.len(), "every slow frame is kept");
    let played = slots as i64 * interval;
    let span = times.last().unwrap() - times[0];
    assert!((played - span).abs() <= interval, "{played} vs {span}");
}

#[test]
fn frames_without_a_time_or_going_backwards_are_skipped() {
    let mut pacer = Pacer::new(8);
    assert_eq!(pacer.slots(ff::AV_NOPTS_VALUE), 0);
    assert_eq!(pacer.slots(10_000), 1);
    assert_eq!(pacer.slots(9_000), 0);
    assert_eq!(pacer.slots(i64::MAX), u32::MAX);
}

#[test]
fn a_flat_plane_survives_scaling_unchanged() {
    let source = vec![200u8; 64 * 64];
    let mut out = Vec::new();
    unsafe { box_scale(source.as_ptr(), 64, 64, 64, 16, 16, &mut out).unwrap() };
    assert_eq!(out.len(), 16 * 16);
    assert!(out.iter().all(|&value| value == 200));
}

#[test]
fn scaling_averages_instead_of_dropping_pixels() {
    let mut source = vec![0u8; 4 * 4];
    source[0] = 255;
    source[1] = 255;
    source[4] = 255;
    source[5] = 255;

    let mut out = Vec::new();
    unsafe { box_scale(source.as_ptr(), 4, 4, 4, 2, 2, &mut out).unwrap() };
    assert_eq!(out, vec![255, 0, 0, 0]);
}

#[test]
fn scaling_reads_rows_at_the_stride_not_the_width() {
    let mut source = vec![9u8; 4 * 8];
    for row in 0..4 {
        for column in 0..4 {
            source[row * 8 + column] = 100;
        }
    }

    let mut out = Vec::new();
    unsafe { box_scale(source.as_ptr(), 8, 4, 4, 2, 2, &mut out).unwrap() };
    assert!(out.iter().all(|&value| value == 100), "padding leaked in: {out:?}");
}

#[test]
fn a_plane_can_grow_without_dividing_by_zero() {
    let source = vec![50u8; 2 * 2];
    let mut out = Vec::new();
    unsafe { box_scale(source.as_ptr(), 2, 2, 2, 5, 5, &mut out).unwrap() };
    assert_eq!(out.len(), 25);
    assert!(out.iter().all(|&value| value == 50));
}

#[test]
fn limited_range_black_and_white_land_on_black_and_white() {
    let mut planes = Planes {
        luma: vec![16, 235],
        blue: vec![128, 128],
        red: vec![128, 128],
        rgb: Vec::new(),
    };
    to_rgb(&mut planes, false);
    assert_eq!(planes.rgb, vec![0, 0, 0, 255, 255, 255]);
}

#[test]
fn full_range_black_and_white_land_on_black_and_white() {
    let mut planes = Planes {
        luma: vec![0, 255],
        blue: vec![128, 128],
        red: vec![128, 128],
        rgb: Vec::new(),
    };
    to_rgb(&mut planes, true);
    assert_eq!(planes.rgb, vec![0, 0, 0, 255, 255, 255]);
}

#[test]
#[ignore = "needs a real clip in NRC_TEST_CLIP"]
fn a_real_clip_turns_into_a_gif_that_starts_with_the_gif_header() {
    let source = std::path::PathBuf::from(std::env::var("NRC_TEST_CLIP").unwrap());
    let destination = std::env::temp_dir().join("nrc-gif-test.gif");
    let _ = std::fs::remove_file(&destination);

    let result = to_gif(&source, &destination, |_, _| Ok(())).unwrap();

    assert!(result.frames > 0, "no frames were written");
    assert!(result.width <= MAX_WIDTH);
    assert_eq!(result.size_bytes, std::fs::metadata(&destination).unwrap().len());

    let bytes = std::fs::read(&destination).unwrap();
    assert_eq!(&bytes[..6], b"GIF89a", "not a GIF");
    assert_eq!(&bytes[bytes.len() - 1..], &[0x3b], "GIF is not terminated");

    println!(
        "{}x{}, {} frames, {:.1} MB, truncated={}",
        result.width,
        result.height,
        result.frames,
        result.size_bytes as f64 / 1e6,
        result.truncated,
    );
}

#[test]
fn red_stays_red_and_blue_stays_blue() {
    let mut planes = Planes {
        luma: vec![82, 41],
        blue: vec![90, 240],
        red: vec![240, 110],
        rgb: Vec::new(),
    };
    to_rgb(&mut planes, false);

    let (r, g, b) = (planes.rgb[0], planes.rgb[1], planes.rgb[2]);
    assert!(r > 200 && g < 60 && b < 60, "expected red, got {r},{g},{b}");

    let (r, g, b) = (planes.rgb[3], planes.rgb[4], planes.rgb[5]);
    assert!(b > 200 && r < 60 && g < 60, "expected blue, got {r},{g},{b}");
}

#[test]
fn rendering_for_a_gif_reaches_past_the_stretches_cut_out() {
    let gap = |start_seconds, end_seconds| norisk_ipc::Span { start_seconds, end_seconds };
    let reach = |removed: &[norisk_ipc::Span], start, seconds| {
        let edit = norisk_ipc::ExportVerticalRequest { removed: removed.to_vec(), ..Default::default() };
        reach(&edit, start, seconds)
    };
    assert_eq!(reach(&[], 2.0, 10.0), 12.0);
    assert_eq!(reach(&[gap(4.0, 7.0)], 2.0, 10.0), 15.0);
    assert_eq!(reach(&[gap(4.0, 7.0), gap(6.0, 8.0)], 2.0, 10.0), 16.0);
    assert_eq!(reach(&[gap(0.0, 3.0)], 2.0, 10.0), 13.0);
    assert_eq!(reach(&[gap(20.0, 30.0)], 2.0, 10.0), 12.0);
    assert_eq!(reach(&[gap(13.0, 14.0), gap(4.0, 7.0)], 2.0, 10.0), 16.0);
}
