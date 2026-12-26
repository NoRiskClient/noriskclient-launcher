#![cfg(any(windows, target_os = "linux"))]

use norisk_capture::render::*;
use norisk_capture::buffer::Packet;
use norisk_capture::av::TIME_BASE_DEN;

fn nine_by_sixteen() -> Ratio {
    norisk_ipc::ClipShape::Vertical.ratio().unwrap()
}

fn cropped(width: u32, height: u32) -> (u32, u32) {
    cropped_to(width, height, nine_by_sixteen())
}

fn cropped_to(width: u32, height: u32, ratio: Ratio) -> (u32, u32) {
    let (left, right, top, bottom) = centre_crop(width, height, ratio);
    (width - left - right, height - top - bottom)
}

#[test]
fn a_landscape_clip_loses_its_sides() {
    assert_eq!(cropped(1920, 1080), (606, 1080));
    assert_eq!(cropped(2560, 1440), (810, 1440));
}

#[test]
fn every_shape_cuts_to_its_own_ratio() {
    for shape in [
        norisk_ipc::ClipShape::Vertical,
        norisk_ipc::ClipShape::Square,
        norisk_ipc::ClipShape::Wide,
    ] {
        let ratio = shape.ratio().unwrap();
        for (width, height) in [(1920, 1080), (2560, 1440), (1280, 720)] {
            let (w, h) = cropped_to(width, height, ratio);
            let got = w as f64 / h as f64;
            let wanted = ratio.0 as f64 / ratio.1 as f64;
            assert!(
                (got - wanted).abs() < 0.02,
                "{shape:?}: {width}x{height} became {w}x{h}, ratio {got:.4} not {wanted:.4}",
            );
            assert!(w <= width && h <= height, "{shape:?} grew the picture");
        }
    }
}

#[test]
fn original_keeps_the_source_size() {
    for (width, height) in [(1920, 1080), (2560, 1440), (1080, 1920), (1000, 1000)] {
        let ratio = crop_ratio(norisk_ipc::ClipShape::Original, width, height);
        assert_eq!(
            centre_crop(width, height, ratio),
            (0, 0, 0, 0),
            "{width}x{height} should lose nothing",
        );
        assert_eq!(cropped_to(width, height, ratio), (width, height));
    }
}

#[test]
fn a_square_cut_of_a_wide_clip_keeps_the_full_height() {
    let (w, h) = cropped_to(1920, 1080, (1, 1));
    assert_eq!(h, 1080);
    assert_eq!(w, 1080);
}

#[test]
fn what_is_left_is_nine_by_sixteen() {
    for (width, height) in [(1920, 1080), (2560, 1440), (3840, 2160), (1280, 720)] {
        let (w, h) = cropped(width, height);
        let ratio = w as f64 / h as f64;
        let wanted = nine_by_sixteen().0 as f64 / nine_by_sixteen().1 as f64;
        assert!(
            (ratio - wanted).abs() < 0.01,
            "{width}x{height} cropped to {w}x{h}, ratio {ratio:.4}",
        );
    }
}

#[test]
fn the_cut_is_centred() {
    let (left, right, _, _) = centre_crop(1920, 1080, nine_by_sixteen());
    assert!(
        left.abs_diff(right) <= 2,
        "the column should sit in the middle: {left} vs {right}",
    );
}

#[test]
fn the_cut_can_sit_anywhere_across_the_picture() {
    let at = |focus: f32| crop_at(1920, 1080, nine_by_sixteen(), (focus, 0.5));
    assert_eq!(at(0.0), (0, 1314, 0, 0));
    assert_eq!(at(1.0), (1314, 0, 0, 0));
    assert_eq!(at(0.5), centre_crop(1920, 1080, nine_by_sixteen()));
    for step in 0..=100 {
        let (left, right, top, bottom) = at(step as f32 / 100.0);
        assert_eq!(left % 2, 0);
        assert_eq!((1920 - left - right, 1080 - top - bottom), (606, 1080));
    }
}

#[test]
fn a_tall_picture_moves_its_cut_up_and_down() {
    let (_, _, top, bottom) = crop_at(1080, 1920, (1, 1), (0.5, 0.0));
    assert_eq!((top, bottom), (0, 840));
    let (_, _, top, bottom) = crop_at(1080, 1920, (1, 1), (0.5, 1.0));
    assert_eq!((top, bottom), (840, 0));
}

#[test]
fn a_missing_or_senseless_focus_means_the_middle() {
    let request = |focus_x| norisk_ipc::ExportVerticalRequest { focus_x, ..Default::default() };
    assert_eq!(focus_of(&request(None)), CENTRE);
    assert_eq!(focus_of(&request(Some(f32::NAN))), CENTRE);
    assert_eq!(focus_of(&request(Some(7.0))).0, 1.0);
}

#[test]
fn every_offset_is_even() {
    for (width, height) in [(1920, 1080), (2559, 1439), (1281, 721), (3840, 2160)] {
        let (left, _, top, _) = centre_crop(width, height, nine_by_sixteen());
        assert_eq!(left % 2, 0, "{width}x{height} crops {left} from the left");
        assert_eq!(top % 2, 0, "{width}x{height} crops {top} from the top");
    }
}

#[test]
fn what_is_left_has_even_sides() {
    for (width, height) in [
        (1920, 1080),
        (2560, 1440),
        (3840, 2160),
        (1280, 720),
        (2559, 1439),
        (1281, 721),
        (1080, 2400),
        (1000, 1000),
    ] {
        let (w, h) = cropped(width, height);
        assert_eq!(w % 2, 0, "{width}x{height} left a {w}-wide column");
        assert_eq!(h % 2, 0, "{width}x{height} left a {h}-tall column");
    }
}

#[test]
fn a_clip_already_taller_than_wide_loses_its_top_and_bottom() {
    let (left, right, top, bottom) = centre_crop(1080, 2400, nine_by_sixteen());
    assert_eq!((left, right), (0, 0), "nothing should come off the sides");
    assert!(top > 0 && bottom > 0);

    let (w, h) = cropped(1080, 2400);
    assert_eq!(w, 1080);
    assert_eq!(h, 1920, "1080 wide at 9:16 is 1920 tall");
}

#[test]
fn a_clip_already_at_the_right_shape_is_left_alone() {
    assert_eq!(centre_crop(1080, 1920, nine_by_sixteen()), (0, 0, 0, 0));
}

#[test]
fn a_square_clip_loses_its_sides() {
    let (w, h) = cropped(1000, 1000);
    assert!(w < h, "a square has to become taller than it is wide: {w}x{h}");
}

const STEP: i64 = TIME_BASE_DEN as i64 / 60;

fn packet(pts: i64, dts: i64, keyframe: bool) -> Packet {
    Packet {
        data: vec![0; 4].into(),
        pts,
        dts,
        keyframe,
    }
}

fn kept(times: &[i64], start: i64, end: i64) -> Vec<i64> {
    let mut last = None;
    times
        .iter()
        .filter_map(|&pts| {
            let placed = place(pts, start, end, last);
            last = placed.or(last);
            placed
        })
        .collect()
}

fn uneven() -> Vec<i64> {
    let gaps = [1_200, 1_700, 1_400, 2_300, 1_500, 900, 1_600, 1_800];
    (0..600)
        .scan(0i64, |at, i| {
            let now = *at;
            *at += gaps[i % gaps.len()];
            Some(now)
        })
        .collect()
}

#[test]
fn kept_frames_keep_their_own_times_inside_the_window() {
    let times = uneven();
    let (start, end) = (100_000, 500_000);

    let out = kept(&times, start, end);
    let inside: Vec<i64> = times
        .iter()
        .copied()
        .filter(|pts| (start..end).contains(pts))
        .collect();

    assert_eq!(out, inside, "a frame was moved, lost or invented");
    assert!(out.iter().all(|pts| (start..end).contains(pts)));
    assert!(out.windows(2).all(|pair| pair[0] < pair[1]));
}

#[test]
fn uneven_frames_span_what_the_source_spans_not_count_times_interval() {
    let times = uneven();
    let (start, end) = (0, *times.last().unwrap() + 1);

    let out = kept(&times, start, end);
    let span = out.last().unwrap() - out.first().unwrap();
    let counted = (out.len() as i64 - 1) * STEP;

    assert_eq!(span, times.last().unwrap() - times.first().unwrap());
    assert_ne!(
        span, counted,
        "the test spacing is too even to tell real times from a counter"
    );
}

#[test]
fn a_frame_that_repeats_or_goes_back_is_dropped_rather_than_sent_twice() {
    let times = [0, STEP, STEP, STEP - 100, 2 * STEP, 3 * STEP];

    assert_eq!(kept(&times, 0, 10 * STEP), vec![0, STEP, 2 * STEP, 3 * STEP]);
}

#[test]
fn a_window_that_makes_no_sense_keeps_nothing_and_does_not_panic() {
    let times = uneven();

    assert!(kept(&times, 500_000, 100_000).is_empty());
    assert!(kept(&times, i64::MAX, i64::MAX).is_empty());
    assert!(kept(&times, i64::MIN, i64::MIN).is_empty());
    assert!(kept(&[], 0, 10).is_empty());
    assert_eq!(kept(&times, i64::MIN, i64::MAX), times);
    assert!(kept(&[i64::MIN, i64::MAX], 0, 10).is_empty());

    assert!(to_decode(&[], 0, 10).is_empty());
    let packets: Vec<Packet> = times.iter().map(|&t| packet(t, t, t == 0)).collect();
    assert!(to_decode(&packets, 500_000, 100_000)
        .iter()
        .all(|p| p.dts <= 100_000));
    assert!(to_decode(&packets, i64::MIN, i64::MIN).is_empty());
    assert_eq!(to_decode(&packets, i64::MAX, i64::MAX).len(), packets.len());
}

#[test]
fn a_nonsense_picture_window_renders_the_whole_cut() {
    let times = uneven();
    let (want_start, want_end) = (100_000, 500_000);

    let (start, end) = norisk_capture::trim::picture_window(
        Some(f64::NAN),
        Some(f64::INFINITY),
        0,
        want_start,
        want_end,
    );

    assert_eq!(kept(&times, start, end), kept(&times, want_start, want_end));
}

#[test]
fn decoding_starts_at_the_keyframe_before_the_window_and_stops_after_it() {
    let packets: Vec<Packet> = (0..600)
        .map(|i| packet(i * STEP, i * STEP, i % 120 == 0))
        .collect();
    let second = TIME_BASE_DEN as i64;
    let (start, end) = (5 * second + STEP / 2, 7 * second);

    let fed = to_decode(&packets, start, end);

    assert!(fed[0].keyframe);
    assert_eq!(fed[0].pts, 4 * second);
    assert_eq!(fed.last().unwrap().pts, end);
    assert!(packets
        .iter()
        .filter(|p| (start..=end).contains(&p.pts))
        .all(|p| fed.contains(p)));
}

#[test]
fn a_window_before_the_first_keyframe_decodes_from_the_first_packet() {
    let packets: Vec<Packet> = (0..60)
        .map(|i| packet(i * STEP, i * STEP, i == 10))
        .collect();

    let fed = to_decode(&packets, 3 * STEP, 20 * STEP);

    assert_eq!(fed[0].pts, 0);
    assert_eq!(fed.len(), 21);
}

#[test]
fn reordered_frames_up_to_the_end_are_all_fed_to_the_decoder() {
    let order = [0, 3, 1, 2, 6, 4, 5, 9, 7, 8];
    let packets: Vec<Packet> = order
        .iter()
        .enumerate()
        .map(|(i, &shown)| packet(shown * STEP, (i as i64 - 1) * STEP, i == 0))
        .collect();
    let end = 4 * STEP;

    let fed = to_decode(&packets, 0, end);

    for shown in 0..=4 {
        assert!(
            fed.iter().any(|p| p.pts == shown * STEP),
            "frame {shown} is shown before the end but was never decoded"
        );
    }
    assert!(fed.iter().all(|p| p.dts <= end));
}

#[test]
fn overlay_sizes_mean_the_same_share_of_the_picture_at_every_resolution() {
    use norisk_ipc::{ClipOverlay, Corner, OverlayKind};

    let arrow = ClipOverlay {
        kind: OverlayKind::Arrow { colour: 0xffffff, thickness: 6, towards: Corner::TopLeft },
        left: 0.1,
        top: 0.2,
        width: 0.3,
        height: 0.4,
        start_seconds: 1.0,
        end_seconds: 2.0,
    };
    let text = ClipOverlay {
        kind: OverlayKind::Text { content: "HI".into(), size: 48, colour: 0, align: Default::default(), vertical: Default::default(), style: Default::default(), emojis: vec![] },
        ..arrow.clone()
    };
    let styled = ClipOverlay {
        kind: OverlayKind::Text { content: "HI".into(), size: 48, colour: 0, align: Default::default(), vertical: Default::default(), style: norisk_ipc::TextStyle::Neon, emojis: vec![] },
        ..arrow.clone()
    };
    assert!(
        matches!(at_frame_height(&styled, 720).kind, OverlayKind::Text { size: 32, style: norisk_ipc::TextStyle::Neon, .. }),
        "the style got lost on the way to the frame",
    );
    let blur = ClipOverlay { kind: OverlayKind::Blur { strength: 12 }, ..arrow.clone() };
    let size = |overlay: &ClipOverlay, height: u32| match at_frame_height(overlay, height).kind {
        OverlayKind::Arrow { thickness, .. } => thickness,
        OverlayKind::Text { size, .. } => size,
        OverlayKind::Blur { strength } => strength,
        OverlayKind::Box { .. } | OverlayKind::Sticker { .. } => 0,
    };

    assert_eq!(size(&arrow, 1080), 6, "1080p is the reference and must not change");
    assert_eq!(size(&arrow, 540), 3);
    assert_eq!(size(&arrow, 2160), 12);
    assert_eq!(size(&text, 720), 32);
    assert_eq!(size(&blur, 672), 7);
    assert_eq!(size(&arrow, 10), 1, "a size never drops to nothing");

    let moved = at_frame_height(&arrow, 720);
    assert_eq!((moved.left, moved.top, moved.width, moved.height), (0.1, 0.2, 0.3, 0.4));
    assert_eq!((moved.start_seconds, moved.end_seconds), (1.0, 2.0));
}

fn span(start_seconds: f64, end_seconds: f64) -> norisk_ipc::Span {
    norisk_ipc::Span { start_seconds, end_seconds }
}

#[test]
fn a_removed_stretch_is_dropped_and_what_follows_closes_the_gap() {
    let second = TIME_BASE_DEN as i64;
    let gaps = Gaps::new(&[span(2.0, 3.0)], 0, 0, 10 * second);
    let times: Vec<i64> = (0..600).map(|i| i * STEP).collect();

    let out: Vec<i64> = times.iter().filter_map(|&pts| gaps.shift(pts)).collect();

    assert_eq!(out.len(), times.len() - 60, "one second of 60 fps frames should go");
    assert!(out.windows(2).all(|pair| pair[1] - pair[0] == STEP), "the join left a hole or an overlap");
    assert_eq!(gaps.shift(2 * second - STEP), Some(2 * second - STEP), "a frame before the cut moved");
    assert_eq!(gaps.shift(2 * second), None, "the cut's first frame stayed");
    assert_eq!(gaps.shift(3 * second - STEP), None, "the cut's last frame stayed");
    assert_eq!(gaps.shift(3 * second), Some(2 * second), "the first frame after the cut did not close the gap");
}

#[test]
fn removed_stretches_merge_and_stay_inside_the_kept_clip() {
    let second = TIME_BASE_DEN as i64;
    let origin = 5 * second;
    let gaps = Gaps::new(
        &[span(6.0, 7.0), span(1.0, 1.5), span(1.25, 2.0), span(-3.0, 0.5), span(9.0, 99.0)],
        origin,
        origin,
        origin + 8 * second,
    );

    assert_eq!(gaps.shift(origin + second / 4), None);
    assert_eq!(gaps.shift(origin + 7 * second / 4), None);
    assert_eq!(gaps.shift(origin + 13 * second / 2), None);
    assert_eq!(gaps.shift(origin + 3 * second), Some(origin + 3 * second / 2));
    assert_eq!(gaps.shift(origin + 15 * second / 2), Some(origin + 5 * second));
}

#[test]
fn a_removed_stretch_that_makes_no_sense_removes_nothing() {
    let gaps = Gaps::new(
        &[span(f64::NAN, 2.0), span(3.0, f64::INFINITY), span(4.0, 3.0), span(1.0, 1.0)],
        0,
        0,
        10 * TIME_BASE_DEN as i64,
    );

    for pts in [12_345, 3 * TIME_BASE_DEN as i64 / 2, 7 * TIME_BASE_DEN as i64 / 2] {
        assert_eq!(gaps.shift(pts), Some(pts));
    }
}

#[test]
fn a_muted_stretch_follows_the_sound_when_an_earlier_stretch_is_cut_out() {
    let second = TIME_BASE_DEN as i64;
    let gaps = Gaps::new(&[span(1.0, 2.0)], 0, 0, 10 * second);
    let cut = |stream, start_seconds, end_seconds| norisk_ipc::TrackCut {
        stream,
        start_seconds,
        end_seconds,
    };

    let after = hushed(&[cut(2, 4.0, 5.0), cut(1, 4.0, 5.0)], 2, 0, &gaps);
    assert_eq!(after, vec![(3 * second, 4 * second)], "the muted stretch did not move back with the sound");

    let across = hushed(&[cut(2, 1.5, 3.0)], 2, 0, &gaps);
    assert_eq!(across, vec![(second, 2 * second)], "a stretch reaching into the cut was not trimmed to it");

    assert!(hushed(&[cut(2, 1.2, 1.8)], 2, 0, &gaps).is_empty(), "a stretch inside the cut still muted something");
    assert!(hushed(&[cut(2, f64::NAN, 3.0)], 2, 0, &gaps).is_empty());
}

#[test]
fn sound_loses_the_same_stretch_as_the_picture() {
    let second = TIME_BASE_DEN as i64;
    let gaps = Gaps::new(&[span(1.0, 2.0)], 0, 0, 5 * second);
    let frame = second / 50;
    let sound: Vec<Packet> = (0..250).map(|i| packet(i * frame, i * frame, true)).collect();

    let closed = gaps.close(&sound);

    assert_eq!(closed.len(), 200);
    assert!(closed.iter().all(|p| p.pts == p.dts));
    assert!(closed.windows(2).all(|pair| pair[1].pts - pair[0].pts == frame));
}

#[test]
#[ignore = "needs a real clip in NRC_TEST_CLIP"]
fn a_real_clip_takes_a_blur_an_arrow_and_some_text() {
    let source = std::path::PathBuf::from(std::env::var("NRC_TEST_CLIP").unwrap());
    let destination = std::env::temp_dir().join("nrc-overlay-test.mp4");
    let _ = std::fs::remove_file(&destination);

    let overlays = vec![
        norisk_ipc::ClipOverlay {
            kind: norisk_ipc::OverlayKind::Text {
                content: "NORISK CLIPS".into(),
                size: 48,
                colour: 0xff3b30,
                align: norisk_ipc::TextAlign::Center,
                vertical: norisk_ipc::TextVertical::Center,
                style: Default::default(),
                emojis: Vec::new(),
            },
            left: 0.08,
            top: 0.62,
            width: 0.84,
            height: 0.2,
            start_seconds: 0.0,
            end_seconds: 999.0,
        },
        norisk_ipc::ClipOverlay {
            kind: norisk_ipc::OverlayKind::Arrow {
                colour: 0xff3b30,
                thickness: 9,
                towards: norisk_ipc::Corner::BottomRight,
            },
            left: 0.55,
            top: 0.12,
            width: 0.3,
            height: 0.3,
            start_seconds: 0.0,
            end_seconds: 999.0,
        },
        norisk_ipc::ClipOverlay {
        kind: norisk_ipc::OverlayKind::Blur { strength: 12 },
        left: 0.0,
        top: 0.0,
        width: 0.45,
        height: 0.22,
        start_seconds: 0.0,
        end_seconds: 999.0,
    }];

    let request = norisk_ipc::ExportVerticalRequest {
        source,
        destination: destination.clone(),
        shape: norisk_ipc::ClipShape::Square,
        overlays,
        ..Default::default()
    };
    let result = render(&request, |_, _| Ok(())).unwrap();

    assert_eq!(result.width, result.height, "a square export was not square");
    println!(
        "{}x{}  {:.1}s  {:.1} MB  -> {}",
        result.width,
        result.height,
        result.duration_seconds,
        result.size_bytes as f64 / 1e6,
        destination.display(),
    );
}

#[test]
#[ignore = "needs a real clip in NRC_TEST_CLIP"]
fn a_cut_render_runs_exactly_as_long_as_the_cut() {
    use norisk_capture::av::TIME_BASE_DEN;

    let source = std::path::PathBuf::from(std::env::var("NRC_TEST_CLIP").unwrap());
    let destination = std::env::temp_dir().join("nrc-cut-render-test.mp4");
    let _ = std::fs::remove_file(&destination);

    let original = norisk_capture::trim::read(&source).unwrap();
    let (start, end) = (1.0, (original.duration_seconds() - 1.0).min(11.0));
    assert!(end - start >= 1.0, "the test clip is too short to cut");

    let request = norisk_ipc::ExportVerticalRequest {
        source,
        destination: destination.clone(),
        shape: norisk_ipc::ClipShape::Original,
        start_seconds: Some(start),
        end_seconds: Some(end),
        ..Default::default()
    };
    render(&request, |_, _| Ok(())).unwrap();

    let written = norisk_capture::trim::read(&destination).unwrap();
    let first = written.video.iter().map(|p| p.pts).min().unwrap();
    let last = written.video.iter().map(|p| p.pts).max().unwrap();
    let frame = TIME_BASE_DEN as i64 / original.track.fps.max(1) as i64;
    let seconds = |ticks: i64| ticks as f64 / TIME_BASE_DEN as f64;

    let video = seconds(last - first + frame);
    let wanted = end - start;
    println!(
        "{} frames, video {video:.3}s for a {wanted:.3}s cut -> {}",
        written.video.len(),
        destination.display(),
    );
    assert!(
        (video - wanted).abs() <= seconds(frame),
        "the picture runs {video:.3}s, not the {wanted:.3}s that was cut"
    );

    let audio_first = written
        .audio
        .first()
        .and_then(|track| track.packets.iter().map(|p| p.pts).min());
    if let Some(audio_first) = audio_first {
        let apart = seconds((audio_first - first).abs());
        println!("sound starts {apart:.3}s away from the picture");
        assert!(apart < 0.1, "sound and picture start {apart:.3}s apart");
    }
}

#[test]
#[ignore = "needs a real clip in NRC_TEST_CLIP"]
fn a_stretch_cut_out_of_the_middle_shortens_picture_and_sound_alike() {
    use norisk_capture::av::TIME_BASE_DEN;

    let source = std::path::PathBuf::from(std::env::var("NRC_TEST_CLIP").unwrap());
    let destination = std::env::temp_dir().join("nrc-removed-render-test.mp4");
    let _ = std::fs::remove_file(&destination);

    let original = norisk_capture::trim::read(&source).unwrap();
    let (start, end) = (1.0, (original.duration_seconds() - 1.0).min(11.0));
    let (gone_from, gone_to) = (start + 2.0, start + 5.0);
    assert!(end > gone_to + 1.0, "the test clip is too short to cut a stretch out of");

    let request = norisk_ipc::ExportVerticalRequest {
        source,
        destination: destination.clone(),
        shape: norisk_ipc::ClipShape::Original,
        start_seconds: Some(start),
        end_seconds: Some(end),
        removed: vec![norisk_ipc::Span { start_seconds: gone_from, end_seconds: gone_to }],
        ..Default::default()
    };
    render(&request, |_, _| Ok(())).unwrap();

    let written = norisk_capture::trim::read(&destination).unwrap();
    let seconds = |ticks: i64| ticks as f64 / TIME_BASE_DEN as f64;
    let frame = TIME_BASE_DEN as i64 / original.track.fps.max(1) as i64;
    let first = written.video.iter().map(|p| p.pts).min().unwrap();
    let last = written.video.iter().map(|p| p.pts).max().unwrap();

    let video = seconds(last - first + frame);
    let wanted = end - start - (gone_to - gone_from);
    println!("video {video:.3}s for {wanted:.3}s kept -> {}", destination.display());
    assert!(
        (video - wanted).abs() <= 2.0 * seconds(frame),
        "the picture runs {video:.3}s, not the {wanted:.3}s that was kept"
    );

    let mut times: Vec<i64> = written.video.iter().map(|p| p.pts).collect();
    times.sort_unstable();
    let widest = times.windows(2).map(|pair| pair[1] - pair[0]).max().unwrap();
    assert!(seconds(widest) < 0.25, "the picture still has a {:.3}s hole", seconds(widest));

    if let Some(track) = written.audio.first() {
        let sound_first = track.packets.iter().map(|p| p.pts).min().unwrap();
        let sound_last = track.packets.iter().map(|p| p.pts).max().unwrap();
        let sound = seconds(sound_last - sound_first);
        println!("sound {sound:.3}s");
        assert!((sound - wanted).abs() < 0.1, "the sound runs {sound:.3}s, not {wanted:.3}s");
    }
}

#[test]
#[ignore = "needs a real clip in NRC_TEST_CLIP"]
fn a_share_copy_is_h264_at_the_same_size_with_only_the_mix_and_the_index_first() {
    let source = std::path::PathBuf::from(std::env::var("NRC_TEST_CLIP").unwrap());
    let destination = std::env::temp_dir().join("nrc-share-render-test.mp4");
    let _ = std::fs::remove_file(&destination);

    let original = norisk_capture::trim::read(&source).unwrap();
    let request = norisk_ipc::ExportVerticalRequest {
        source,
        destination: destination.clone(),
        shape: norisk_ipc::ClipShape::Original,
        bitrate_kbps: Some(6_000),
        faststart: true,
        ..Default::default()
    };
    let result = render(&request, |_, _| Ok(())).unwrap();

    let written = norisk_capture::trim::read(&destination).unwrap();
    println!(
        "{:?} {}x{} @{} with {} track(s) -> H.264 {}x{} @{}, {:.1} MB -> {}",
        original.track.codec,
        original.track.width,
        original.track.height,
        original.track.fps,
        original.audio.len(),
        written.track.width,
        written.track.height,
        written.track.fps,
        result.size_bytes as f64 / 1e6,
        destination.display(),
    );
    assert_eq!(written.track.codec, norisk_ipc::ClipCodec::H264);
    assert_eq!((written.track.width, written.track.height), (original.track.width & !1, original.track.height & !1));
    assert_eq!(written.track.fps, original.track.fps);
    assert_eq!(written.audio.len(), original.audio.len().min(1));

    let bytes = std::fs::read(&destination).unwrap();
    let at = |name: &[u8]| bytes.windows(4).position(|w| w == name).unwrap();
    assert!(at(b"moov") < at(b"mdat"), "the index is not in front");
}

#[test]
#[ignore = "needs a real clip in NRC_TEST_CLIP"]
fn a_clip_with_every_track_turned_down_is_written_without_sound() {
    let source = std::path::PathBuf::from(std::env::var("NRC_TEST_CLIP").unwrap());
    let destination = std::env::temp_dir().join("nrc-silent-render-test.mp4");
    let _ = std::fs::remove_file(&destination);

    let tracks = norisk_capture::trim::read(&source).unwrap().audio.len() as u32;
    assert!(tracks > 1, "the test clip has no separate tracks");
    let request = norisk_ipc::ExportVerticalRequest {
        source,
        destination: destination.clone(),
        shape: norisk_ipc::ClipShape::Original,
        start_seconds: Some(1.0),
        end_seconds: Some(3.0),
        levels: (1..tracks)
            .map(|stream| norisk_ipc::TrackLevel {
                stream,
                volume: 0,
                offset_seconds: 0.0,
                start_seconds: None,
                end_seconds: None,
            })
            .collect(),
        ..Default::default()
    };
    render(&request, |_, _| Ok(())).unwrap();

    let written = norisk_capture::trim::read(&destination).unwrap();
    assert!(!written.video.is_empty());
    assert!(written.audio.is_empty(), "the muted sound came back");
}

#[test]
#[ignore = "needs a real clip in NRC_TEST_CLIP"]
fn a_backdrop_render_keeps_the_whole_picture_in_a_full_size_frame() {
    let source = std::path::PathBuf::from(std::env::var("NRC_TEST_CLIP").unwrap());
    let original = norisk_capture::trim::read(&source).unwrap().track;
    for shape in [
        norisk_ipc::ClipShape::Vertical,
        norisk_ipc::ClipShape::Square,
        norisk_ipc::ClipShape::Wide,
    ] {
        let destination = std::env::temp_dir().join(format!("nrc-backdrop-{shape:?}.mp4"));
        let _ = std::fs::remove_file(&destination);
        let request = norisk_ipc::ExportVerticalRequest {
            source: source.clone(),
            destination: destination.clone(),
            shape,
            backdrop: true,
            start_seconds: Some(1.0),
            end_seconds: Some(2.0),
            ..Default::default()
        };
        let started = std::time::Instant::now();
        let result = render(&request, |_, _| Ok(())).unwrap();
        println!("{shape:?} {}x{} in {:?} -> {}", result.width, result.height, started.elapsed(), destination.display());

        let plan = norisk_capture::backdrop::layout(original.width, original.height, shape.ratio().unwrap()).unwrap();
        let written = norisk_capture::trim::read(&destination).unwrap();
        assert_eq!((written.track.width, written.track.height), (plan.width, plan.height));
        assert_eq!(result.width.min(result.height), original.width.min(original.height));
    }
}

#[test]
fn the_picture_gets_what_a_size_limit_leaves_over() {
    assert!(fitted_kbps(20_000_000, 60.0) < 2_667);
    assert!(fitted_kbps(20_000_000, 60.0) > 2_000);
    assert_eq!(fitted_kbps(20_000_000, 1.0), 20_000);
    assert_eq!(fitted_kbps(20_000_000, 3_600.0), 500);
    assert_eq!(fitted_kbps(20_000_000, 0.0), 500);
}
