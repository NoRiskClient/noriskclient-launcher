#![cfg(any(windows, target_os = "linux"))]

use norisk_capture::av::TIME_BASE_DEN;
use norisk_capture::fade::{sink, Fades};
use norisk_capture::render::{render, Gaps};
use norisk_capture::sound::{lay, samples_at, Voice};

const SECOND: i64 = TIME_BASE_DEN as i64;

fn fades(opening: f64, closing: f64, seconds: i64) -> Fades {
    let request = norisk_ipc::ExportVerticalRequest {
        fade_in_seconds: opening,
        fade_out_seconds: closing,
        ..Default::default()
    };
    Fades::new(&request, seconds * SECOND)
}

#[test]
fn a_fade_rises_from_nothing_and_falls_back_to_nothing() {
    let fades = fades(1.0, 2.0, 10);
    for (at, wanted) in [(0.0, 0.0), (0.5, 0.5), (1.0, 1.0), (5.0, 1.0), (8.0, 1.0), (9.0, 0.5), (10.0, 0.0)] {
        assert!((fades.level(at) - wanted).abs() < 1e-6, "{at}s has level {}", fades.level(at));
    }
}

#[test]
fn senseless_fades_change_nothing_and_long_ones_are_capped() {
    assert!(!fades(f64::NAN, -1.0, 10).any());
    assert!(!fades(0.0, 0.0, 10).any());
    assert_eq!(fades(60.0, 0.0, 10).level(3.0), 1.0);
}

#[test]
fn two_fades_longer_than_the_clip_share_it() {
    let fades = fades(3.0, 1.0, 2);
    assert!((fades.level(1.5) - 1.0).abs() < 1e-6);
    assert!((fades.level(0.75) - 0.5).abs() < 1e-6);
    assert!(fades.level(2.0) < 1e-6);
}

#[test]
fn fading_a_row_ends_exactly_at_black() {
    let mut row = [16u8, 235, 100, 0, 255];
    sink(&mut row, 16, 0.0);
    assert_eq!(row, [16; 5]);
    let mut row = [16u8, 236];
    sink(&mut row, 16, 0.5);
    assert_eq!(row, [16, 126]);
}

#[test]
fn what_is_kept_is_everything_between_the_cuts() {
    let span = |start_seconds, end_seconds| norisk_ipc::Span { start_seconds, end_seconds };
    let gaps = Gaps::new(&[span(2.0, 3.0), span(8.0, 20.0)], 0, SECOND, 10 * SECOND);
    assert_eq!(gaps.kept(SECOND, 10 * SECOND), [(SECOND, 2 * SECOND), (3 * SECOND, 8 * SECOND)]);
    assert_eq!(Gaps::new(&[], 0, 0, 5).kept(0, 5), [(0, 5)]);
}

#[test]
fn a_piece_of_sound_is_laid_where_it_belongs_and_nowhere_else() {
    let voice = Voice { samples: vec![0.5; 2_000], first: -100 };
    assert_eq!(voice.frame(-101), [0.0, 0.0]);
    assert_eq!(voice.frame(-100), [0.5, 0.5]);
    assert_eq!(voice.frame(900), [0.0, 0.0]);

    let mut mixed = vec![0.0; 1_000];
    lay(&mut mixed, 100, 400, 2.0, |step| voice.frame(step as i64));
    assert!(mixed[..200].iter().chain(&mixed[992..]).all(|value| *value == 0.0));
    assert_eq!(mixed[500], 1.0);
    assert!(mixed[200] > 0.0 && mixed[200] < 0.1, "the seam clicks");
    assert!(mixed[991] < 0.1, "the end clicks");
}

#[test]
fn two_pieces_side_by_side_leave_no_dip_between_them() {
    let mut mixed = vec![0.0; 2_000];
    lay(&mut mixed, 0, 500, 1.0, |_| [0.5; 2]);
    lay(&mut mixed, 500, 900, 1.0, |_| [0.5; 2]);
    assert!(mixed[200..1_800].iter().all(|value| (value - 0.5).abs() < 1e-6));
}

#[test]
fn ticks_and_samples_agree_over_a_whole_hour() {
    assert_eq!(samples_at(SECOND), 48_000);
    assert_eq!(samples_at(3_600 * SECOND), 3_600 * 48_000);
}

#[test]
#[ignore = "needs a real clip in NRC_TEST_CLIP"]
fn a_faded_render_keeps_its_length_and_its_sound() {
    let source = std::path::PathBuf::from(std::env::var("NRC_TEST_CLIP").unwrap());
    let destination = std::env::temp_dir().join("nrc-fade-render-test.mp4");
    let _ = std::fs::remove_file(&destination);
    let request = norisk_ipc::ExportVerticalRequest {
        source,
        destination: destination.clone(),
        shape: norisk_ipc::ClipShape::Original,
        start_seconds: Some(1.0),
        end_seconds: Some(9.0),
        removed: vec![norisk_ipc::Span { start_seconds: 3.0, end_seconds: 5.0 }],
        fade_in_seconds: 1.0,
        fade_out_seconds: 2.0,
        ..Default::default()
    };
    render(&request, |_, _| Ok(())).unwrap();

    let written = norisk_capture::trim::read(&destination).unwrap();
    assert!((written.duration_seconds() - 6.0).abs() < 0.04, "{}", written.duration_seconds());
    let sound: Vec<i64> = written.audio[0].packets.iter().map(|packet| packet.pts).collect();
    let seconds = (sound.last().unwrap() - written.first_pts) as f64 / SECOND as f64;
    assert!((seconds - 6.0).abs() < 0.05, "the sound ends at {seconds:.3}s");
}
