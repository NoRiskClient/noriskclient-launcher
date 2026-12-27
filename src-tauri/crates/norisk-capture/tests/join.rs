#![cfg(any(windows, target_os = "linux"))]

use norisk_capture::av::TIME_BASE_DEN;
use norisk_capture::join::{joins, mix, slide, Join, Side};
use norisk_capture::pace::Pace;
use norisk_ipc::{ExportVerticalRequest, Span, SpeedSpan, Transition, TransitionKind};

const SECOND: i64 = TIME_BASE_DEN as i64;

fn edit(removed: &[(f64, f64)], transitions: &[(f64, TransitionKind, f64)]) -> ExportVerticalRequest {
    ExportVerticalRequest {
        removed: removed
            .iter()
            .map(|&(start_seconds, end_seconds)| Span { start_seconds, end_seconds })
            .collect(),
        transitions: transitions
            .iter()
            .map(|&(at_seconds, kind, seconds)| Transition { at_seconds, kind, seconds })
            .collect(),
        ..Default::default()
    }
}

fn found(request: &ExportVerticalRequest) -> Vec<Join> {
    let pace = Pace::new(request, 0, 0, 20 * SECOND);
    joins(request, &pace, 0, 0, 20 * SECOND)
}

fn seconds(ticks: i64) -> f64 {
    ticks as f64 / SECOND as f64
}

#[test]
fn a_transition_sits_in_the_middle_of_its_cut_and_leaves_the_length_alone() {
    let request = edit(&[(5.0, 9.0), (14.0, 15.0)], &[(5.0, TransitionKind::Crossfade, 1.0)]);
    let found = found(&request);
    assert_eq!(found.len(), 1);
    assert_eq!((found[0].from, found[0].to, found[0].shown), (5 * SECOND, 9 * SECOND, 5 * SECOND));
    assert_eq!(found[0].along(5 * SECOND - SECOND / 2), Some(-1.0));
    assert_eq!(found[0].along(5 * SECOND), Some(0.0));
    assert_eq!(found[0].along(5 * SECOND + SECOND / 2), None);
}

#[test]
fn the_other_picture_runs_on_through_what_was_cut_out() {
    let join = found(&edit(&[(5.0, 9.0)], &[(5.0, TransitionKind::Slide, 1.0)]))[0];
    let at = |shown: f64| {
        let (side, pts) = join.partner((shown * SECOND as f64) as i64);
        (side, seconds(pts))
    };
    assert_eq!(at(4.5), (Side::After, 8.5));
    assert_eq!(at(5.0), (Side::Before, 5.0));
    assert_eq!(at(5.25), (Side::Before, 5.25));
}

#[test]
fn a_transition_is_never_longer_than_its_surroundings_allow() {
    let half = |removed: &[(f64, f64)], kind| {
        found(&edit(removed, &[(5.0, kind, 2.0)])).first().map_or(0.0, |join| seconds(join.half))
    };
    assert_eq!(half(&[(5.0, 9.0)], TransitionKind::Crossfade), 1.0);
    assert!((half(&[(5.0, 5.4)], TransitionKind::Crossfade) - 0.4).abs() < 1e-4);
    assert_eq!(half(&[(5.0, 5.4)], TransitionKind::Black), 1.0);
    assert!((half(&[(5.0, 9.0), (9.6, 12.0)], TransitionKind::Black) - 0.3).abs() < 1e-4);
    assert!((half(&[(0.5, 4.0), (5.0, 9.0)], TransitionKind::Crossfade) - 0.5).abs() < 1e-4);
    assert_eq!(half(&[(5.0, 5.02)], TransitionKind::Crossfade), 0.0);
}

#[test]
fn a_transition_away_from_any_cut_or_without_sense_does_nothing() {
    for transition in [
        (3.0, TransitionKind::Crossfade, 1.0),
        (5.0, TransitionKind::Crossfade, f64::NAN),
        (f64::NAN, TransitionKind::Black, 1.0),
        (5.0, TransitionKind::Black, -1.0),
    ] {
        assert!(found(&edit(&[(5.0, 9.0)], &[transition])).is_empty(), "{transition:?}");
    }
    assert!(found(&edit(&[(0.0, 5.0)], &[(2.0, TransitionKind::Black, 1.0)])).is_empty());
}

#[test]
fn slow_motion_around_the_cut_uses_up_less_of_what_was_cut_out() {
    let mut request = edit(&[(5.0, 9.0)], &[(5.0, TransitionKind::Crossfade, 1.0)]);
    request.speeds = vec![SpeedSpan { start_seconds: 9.0, end_seconds: 12.0, rate: 0.5 }];
    let join = found(&request)[0];
    assert_eq!((join.rate_before, join.rate_after), (1.0, 0.5));
    let (side, pts) = join.partner(join.shown - SECOND / 2);
    assert_eq!((side, seconds(pts)), (Side::After, 8.75));
}

#[test]
fn the_sound_keeps_its_strength_across_a_crossfade_and_is_silent_in_the_black() {
    let join = found(&edit(&[(5.0, 9.0)], &[(5.0, TransitionKind::Crossfade, 1.0)]))[0];
    for step in 0..=100 {
        let shown = join.shown - join.half + join.half * step / 50;
        let (before, after) = (join.loudness(Side::Before, shown), join.loudness(Side::After, shown));
        assert!((before * before + after * after - 1.0).abs() < 1e-5, "{before} {after}");
    }
    let black = found(&edit(&[(5.0, 9.0)], &[(5.0, TransitionKind::Black, 1.0)]))[0];
    assert_eq!(black.loudness(Side::Before, black.shown), 0.0);
    assert_eq!(black.loudness(Side::After, black.shown), 0.0);
    assert_eq!(black.loudness(Side::Before, black.shown - black.half), 1.0);
}

#[test]
fn mixing_starts_with_one_picture_and_ends_with_the_other() {
    let after = [235u8, 16, 128];
    for (share, wanted) in [(0.0, [16u8, 235, 90]), (1.0, after), (0.5, [126, 126, 109])] {
        let mut row = [16u8, 235, 90];
        mix(&mut row, &after, share);
        assert_eq!(row, wanted);
    }
}

#[test]
fn a_slide_never_leaves_a_hole_and_moves_only_as_far_as_the_cut_out_frame() {
    let before: Vec<u8> = (0..20).collect();
    let after: Vec<u8> = (100..120).collect();
    for moved in 0..=8 {
        let mut row = before.clone();
        slide(&mut row, &after, (6, 8), moved);
        let seam = 14 - moved;
        assert_eq!(row[..seam], before[moved..moved + seam]);
        assert_eq!(row[seam..], after[6..6 + 20 - seam]);
    }
    let mut row = before.clone();
    slide(&mut row, &after, (0, 20), 20);
    assert_eq!(row, after);
    slide(&mut row, &before, (30, 90), 70);
}

#[test]
#[ignore = "needs a real clip in NRC_TEST_CLIP"]
fn a_render_with_a_transition_has_as_many_frames_as_one_without() {
    let source = std::path::PathBuf::from(std::env::var("NRC_TEST_CLIP").unwrap());
    let frames = |transitions: &[(f64, TransitionKind, f64)], speeds: &[SpeedSpan]| {
        let destination = std::env::temp_dir().join("nrc-join-render-test.mp4");
        let _ = std::fs::remove_file(&destination);
        let request = ExportVerticalRequest {
            source: source.clone(),
            destination: destination.clone(),
            shape: norisk_ipc::ClipShape::Original,
            start_seconds: Some(1.0),
            end_seconds: Some(9.0),
            speeds: speeds.to_vec(),
            ..edit(&[(3.0, 5.0)], transitions)
        };
        norisk_capture::render::render(&request, |_, _| Ok(())).unwrap();
        norisk_capture::trim::read(&destination).unwrap().video.len()
    };
    let slow = [SpeedSpan { start_seconds: 2.0, end_seconds: 6.0, rate: 0.5 }];
    for speeds in [&[][..], &slow] {
        let plain = frames(&[], speeds);
        for kind in [TransitionKind::Crossfade, TransitionKind::Black, TransitionKind::Slide, TransitionKind::Zoom] {
            assert_eq!(frames(&[(3.0, kind, 1.0)], speeds), plain, "{kind:?}");
        }
    }
}
