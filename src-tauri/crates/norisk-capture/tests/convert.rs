#![cfg(windows)]

use norisk_capture::capture::convert::*;



#[test]
fn a_windowed_game_gets_its_own_ratio_not_the_presets() {
    assert_eq!(fit_output((1920, 1007), (1920, 1080)), (1920, 1006));
}

#[test]
fn an_odd_or_single_pixel_side_is_rounded_to_something_even() {
    assert_eq!(fit_output((120, 1), (1280, 720)), (120, 2));
    assert_eq!(fit_output((146, 28), (1280, 720)), (146, 28));
}

#[test]
fn a_larger_source_is_scaled_down_to_the_cap() {
    assert_eq!(fit_output((2560, 1440), (1920, 1080)), (1920, 1080));
    assert_eq!(fit_output((3840, 2160), (1280, 720)), (1280, 720));
}

#[test]
fn a_smaller_source_is_left_alone() {
    assert_eq!(fit_output((854, 480), (1920, 1080)), (854, 480));
}

#[test]
fn extents_are_always_even() {
    for source in [(1921, 1007), (1003, 777), (33, 17)] {
        let (w, h) = fit_output(source, (1920, 1080));
        assert_eq!(w % 2, 0, "width {w} from {source:?} is odd");
        assert_eq!(h % 2, 0, "height {h} from {source:?} is odd");
    }
}

#[test]
fn the_result_never_exceeds_the_cap() {
    for source in [(3840, 1080), (1080, 3840), (5000, 5000), (1920, 1007)] {
        let (w, h) = fit_output(source, (1920, 1080));
        assert!(w <= 1920 && h <= 1080, "{source:?} produced {w}x{h}");
    }
}

#[test]
fn a_degenerate_source_falls_back_to_the_cap() {
    assert_eq!(fit_output((0, 0), (1920, 1080)), (1920, 1080));
}

#[test]
fn fitting_the_output_leaves_nothing_to_letterbox() {
    for source in [(1920, 1007), (2560, 1440), (854, 480), (1600, 900)] {
        let out = fit_output(source, (1920, 1080));
        let (left, top, right, bottom) = fit_preserving_aspect(source, out);
        assert_eq!(
            (left, top, right, bottom),
            (0, 0, out.0 as i32, out.1 as i32),
            "{source:?} -> {out:?} should fill the frame"
        );
    }
}

#[test]
fn a_matching_aspect_fills_the_frame() {
    assert_eq!(
        fit_preserving_aspect((1920, 1080), (1920, 1080)),
        (0, 0, 1920, 1080)
    );
    assert_eq!(
        fit_preserving_aspect((2560, 1440), (1920, 1080)),
        (0, 0, 1920, 1080)
    );
}

#[test]
fn a_wider_source_gets_bars_top_and_bottom() {
    let (left, top, right, bottom) = fit_preserving_aspect((1936, 1048), (1920, 1080));
    assert_eq!((left, right), (0, 1920), "should span the full width");
    assert!(top > 0 && bottom < 1080, "should be letterboxed");
    assert_eq!(top, (1080 - (bottom - top)) / 2, "should be centred");
}

#[test]
fn a_taller_source_gets_bars_left_and_right() {
    let (left, top, right, bottom) = fit_preserving_aspect((1000, 1000), (1920, 1080));
    assert_eq!((top, bottom), (0, 1080), "should span the full height");
    assert!(left > 0 && right < 1920, "should be pillarboxed");
    assert_eq!(left, (1920 - (right - left)) / 2, "should be centred");
}

#[test]
fn extents_stay_even_for_nv12_chroma() {
    for source in [(1001, 999), (1937, 1049), (333, 777)] {
        let (left, top, right, bottom) = fit_preserving_aspect(source, (1920, 1080));
        assert_eq!((right - left) % 2, 0, "odd width for {source:?}");
        assert_eq!((bottom - top) % 2, 0, "odd height for {source:?}");
    }
}

#[test]
fn a_degenerate_size_falls_back_to_the_full_frame() {
    assert_eq!(fit_preserving_aspect((0, 0), (1920, 1080)), (0, 0, 1920, 1080));
}
