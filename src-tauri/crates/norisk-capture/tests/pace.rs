#![cfg(any(windows, target_os = "linux"))]

use norisk_capture::av::TIME_BASE_DEN;
use norisk_capture::gif::reach;
use norisk_capture::pace::{repeats, Pace, Piece};
use norisk_capture::render::render;
use norisk_capture::sound::Voice;
use norisk_capture::stretch::stretched;
use norisk_ipc::{ExportVerticalRequest, Span, SpeedSpan};

const SECOND: i64 = TIME_BASE_DEN as i64;

fn speed(start_seconds: f64, end_seconds: f64, rate: f64) -> SpeedSpan {
    SpeedSpan { start_seconds, end_seconds, rate }
}

fn edit(speeds: &[SpeedSpan], removed: &[(f64, f64)]) -> ExportVerticalRequest {
    ExportVerticalRequest {
        speeds: speeds.to_vec(),
        removed: removed
            .iter()
            .map(|&(start_seconds, end_seconds)| Span { start_seconds, end_seconds })
            .collect(),
        ..Default::default()
    }
}

#[test]
fn slow_stretches_take_longer_and_fast_ones_shorter() {
    let pace = Pace::new(&edit(&[speed(2.0, 4.0, 0.5), speed(6.0, 8.0, 2.0)], &[]), 0, 0, 10 * SECOND);
    let out: Vec<i64> = [0, 2, 3, 4, 6, 7, 8, 10].map(|at| pace.squeeze(at * SECOND) * 2 / SECOND).to_vec();
    assert_eq!(out, [0, 4, 8, 12, 16, 17, 18, 22]);
    assert_eq!((pace.rate_at(SECOND), pace.rate_at(3 * SECOND), pace.rate_at(4 * SECOND)), (1.0, 0.5, 1.0));
}

#[test]
fn a_cut_inside_a_slow_stretch_is_not_stretched() {
    let pace = Pace::new(&edit(&[speed(2.0, 6.0, 0.5)], &[(3.0, 5.0)]), 0, 0, 10 * SECOND);
    assert_eq!(pace.squeeze(10 * SECOND), 10 * SECOND);
    assert_eq!(pace.shift(4 * SECOND), None);
    let piece = |from: i64, to: i64, rate| Piece { from: from * SECOND, to: to * SECOND, rate };
    assert_eq!(
        pace.pieces(0, 10 * SECOND),
        [piece(0, 2, 1.0), piece(2, 3, 0.5), piece(5, 6, 0.5), piece(6, 10, 1.0)]
    );
}

#[test]
fn the_pieces_add_up_to_the_result_without_a_gap() {
    let speeds = [speed(0.3, 1.7, 0.25), speed(1.7, 2.9, 0.75), speed(4.1, 7.3, 1.5), speed(7.7, 99.0, 0.5)];
    let (start, end) = (SECOND / 7, 9 * SECOND + 13);
    let pace = Pace::new(&edit(&speeds, &[(1.1, 2.2), (5.0, 5.5), (8.0, 8.3)]), 0, start, end);
    let mut at = pace.squeeze(start);
    assert_eq!(at, start);
    for piece in pace.pieces(start, end) {
        assert!((pace.squeeze(piece.from) - at).abs() <= 1);
        at = pace.squeeze(piece.from) + ((piece.to - piece.from) as f64 / piece.rate).round() as i64;
    }
    assert!((pace.squeeze(end) - at).abs() <= 1);
}

#[test]
fn overlapping_and_senseless_speeds_are_put_right() {
    let speeds = [speed(2.0, 4.0, 0.5), speed(3.0, 5.0, 0.25), speed(f64::NAN, 9.0, 0.5), speed(6.0, 7.0, f64::NAN)];
    let pace = Pace::new(&edit(&speeds, &[]), 0, 0, 10 * SECOND);
    assert_eq!(pace.squeeze(10 * SECOND), (10 + 2 + 3) * SECOND);
    assert!(Pace::new(&edit(&[speed(1.0, 2.0, 1.0)], &[]), 0, 0, 10 * SECOND).even());
}

#[test]
fn a_gif_reads_less_of_a_slowed_clip() {
    assert_eq!(reach(&edit(&[speed(0.0, 4.0, 0.5)], &[]), 0.0, 10.0), 6.0);
    assert_eq!(reach(&edit(&[speed(0.0, 20.0, 0.5)], &[]), 2.0, 10.0), 7.0);
    assert_eq!(reach(&edit(&[speed(0.0, 20.0, 2.0)], &[(1.0, 2.0)]), 0.0, 5.0), 11.0);
}

#[test]
fn a_held_picture_is_repeated_up_to_the_next_one() {
    assert_eq!(repeats(0, 6000, 1500).collect::<Vec<_>>(), [1500, 3000, 4500]);
    assert_eq!(repeats(0, 1500, 1500).count(), 0);
    assert_eq!(repeats(0, 2000, 1500).count(), 0);
}

fn tone(hertz: f32, seconds: usize) -> Voice {
    let samples = (0..48_000 * seconds)
        .flat_map(|at| [(at as f32 * hertz * std::f32::consts::TAU / 48_000.0).sin() * 0.5; 2])
        .collect();
    Voice { samples, first: 0 }
}

#[test]
fn slowed_sound_keeps_its_pitch_and_its_loudness() {
    for hertz in [110.0, 440.0, 1000.0] {
        for rate in [0.25, 0.5, 0.75, 1.5, 2.0] {
            let made = stretched(&tone(hertz, 4), 24_000, rate, 48_000);
            assert_eq!(made.len(), 2 * 48_000);
            let left: Vec<f32> = made.iter().step_by(2).copied().collect();
            let rises = left.windows(2).filter(|pair| pair[0] < 0.0 && pair[1] >= 0.0).count() as f32;
            assert!((rises - hertz).abs() <= hertz * 0.02 + 1.0, "{hertz} Hz at {rate} became {rises}");
            for part in left.chunks(4800) {
                let loud = (part.iter().map(|sample| sample * sample).sum::<f32>() / part.len() as f32).sqrt();
                assert!((0.32..0.38).contains(&loud), "{hertz} Hz at {rate} is {loud} loud");
            }
        }
    }
}

#[test]
#[ignore = "needs a real clip in NRC_TEST_CLIP"]
fn a_slowed_render_is_as_long_as_it_should_be_in_picture_and_sound() {
    let source = std::path::PathBuf::from(std::env::var("NRC_TEST_CLIP").unwrap());
    let destination = std::env::temp_dir().join("nrc-pace-render-test.mp4");
    let _ = std::fs::remove_file(&destination);
    let request = ExportVerticalRequest {
        source: source.clone(),
        destination: destination.clone(),
        shape: norisk_ipc::ClipShape::Original,
        start_seconds: Some(1.0),
        end_seconds: Some(7.0),
        ..edit(&[speed(2.0, 3.0, 0.5), speed(4.0, 5.0, 0.25), speed(5.0, 6.0, 2.0)], &[])
    };
    render(&request, |_, _| Ok(())).unwrap();

    let fps = f64::from(norisk_capture::trim::read(&source).unwrap().track.fps);
    let written = norisk_capture::trim::read(&destination).unwrap();
    let wanted = 9.5;
    assert!((written.duration_seconds() - wanted).abs() < 0.05, "{} s", written.duration_seconds());
    assert!((written.video.len() as f64 - wanted * fps).abs() <= 3.0, "{} frames", written.video.len());
    for track in &written.audio {
        let sound = track.packets.len() as f64 * 1024.0 / 48_000.0;
        assert!((sound - wanted).abs() < 0.06, "{sound} s of sound");
    }
}
