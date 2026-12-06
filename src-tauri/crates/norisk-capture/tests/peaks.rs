use norisk_capture::buffer::peaks::*;

const TB: i64 = 90_000;
const RATE: u32 = 48_000;

fn ring() -> PeakRing {
    PeakRing::new(30.0, TB, RATE, 2)
}

fn per_point() -> usize {
    (RATE as i64 * POINT_MS / 1_000) as usize
}

fn tone(frames: usize, amplitude: f32) -> Vec<f32> {
    vec![amplitude; frames * 2]
}

fn at(count: i64) -> i64 {
    count * 10_000
}

#[test]
fn one_point_covers_the_span_it_promises() {
    let mut ring = ring();
    ring.push(&tone(per_point() * 5, 0.5), 0);

    assert_eq!(ring.len(), 5, "five points for five spans of audio");

    let points = ring.extract(i64::MIN, i64::MAX);
    assert_eq!(
        points[1].pts - points[0].pts,
        POINT_MS * TB / 1_000,
        "points should sit {POINT_MS} ms apart on the clip's own clock"
    );
}

#[test]
fn small_blocks_accumulate_into_whole_points() {
    let mut whole = ring();
    let mut dribbled = ring();

    whole.push(&tone(per_point() * 4, 0.5), 0);

    let chunk = per_point() / 4;
    for i in 0..16 {
        let when = i as i64 * chunk as i64 * SECOND_100NS / RATE as i64;
        dribbled.push(&tone(chunk, 0.5), when);
    }

    assert_eq!(
        whole.len(),
        dribbled.len(),
        "the block size the driver picks must not change the resolution"
    );
    assert_eq!(
        whole.extract(i64::MIN, i64::MAX),
        dribbled.extract(i64::MIN, i64::MAX)
    );
}

#[test]
fn the_loudest_sample_in_a_span_is_what_survives() {
    let mut ring = ring();

    let mut block = tone(per_point(), 0.1);
    block[per_point()] = 0.9; // one spike, mid span
    ring.push(&block, 0);

    assert_eq!(
        ring.extract(i64::MIN, i64::MAX)[0].value,
        quantise(0.9),
        "a waveform that averages a spike away hides the moment worth cutting to"
    );
}

#[test]
fn a_negative_swing_counts_as_loud_as_a_positive_one() {
    let mut ring = ring();
    ring.push(&tone(per_point(), -0.7), 0);
    assert_eq!(ring.extract(i64::MIN, i64::MAX)[0].value, quantise(0.7));
}

#[test]
fn silence_reads_as_zero_and_full_scale_as_the_top() {
    let mut ring = ring();
    ring.push(&tone(per_point(), 0.0), 0);
    ring.push(&tone(per_point(), 1.0), at(POINT_MS));

    let points = ring.extract(i64::MIN, i64::MAX);
    assert_eq!(points[0].value, 0);
    assert_eq!(points[1].value, 255);
}

#[test]
fn anything_past_full_scale_is_held_at_the_top() {
    assert_eq!(quantise(4.0), 255);
    assert_eq!(quantise(-4.0), 0);
}

#[test]
fn the_window_bounds_what_is_kept() {
    let mut ring = PeakRing::new(10.0, TB, RATE, 2);
    for i in 0..(60 * 1_000 / POINT_MS) {
        ring.push(&tone(per_point(), 0.5), at(i * POINT_MS));
    }

    let points = ring.extract(i64::MIN, i64::MAX);
    let held = (points.last().unwrap().pts - points[0].pts) as f64 / TB as f64;
    assert!(held >= 10.0, "must hold the window, held {held:.1}s");
    assert!(held <= 14.0, "grew past window plus slack: {held:.1}s");
}

#[test]
fn a_window_of_peaks_is_small_enough_to_ship_in_a_sidecar() {
    let mut ring = ring();
    for i in 0..(120 * 1_000 / POINT_MS) {
        ring.push(&tone(per_point(), 0.5), at(i * POINT_MS));
    }

    assert!(
        ring.len() < 4_000,
        "a 30 s envelope should be a couple of kilobytes, got {}",
        ring.len()
    );
}

#[test]
fn extraction_keeps_to_the_range_it_was_given() {
    let mut ring = ring();
    for i in 0..500 {
        ring.push(&tone(per_point(), 0.5), at(i * POINT_MS));
    }

    let from = 2 * TB;
    let to = 5 * TB;
    let points = ring.extract(from, to);

    assert!(!points.is_empty());
    assert!(points.first().unwrap().pts >= from);
    assert!(points.last().unwrap().pts <= to);
}

#[test]
fn an_inverted_range_extracts_nothing() {
    let mut ring = ring();
    ring.push(&tone(48_000, 0.5), 0);
    assert!(ring.extract(5 * TB, TB).is_empty());
}

#[test]
fn flushing_releases_the_half_collected_tail() {
    let mut ring = ring();

    ring.push(&tone(per_point() / 3, 0.6), 0);
    assert_eq!(ring.len(), 0, "a partial span is not a point yet");

    ring.flush();
    assert_eq!(ring.len(), 1, "the tail of a clip still has to be drawn");
    assert_eq!(ring.extract(i64::MIN, i64::MAX)[0].value, quantise(0.6));
}

#[test]
fn flushing_an_empty_ring_is_harmless() {
    let mut ring = ring();
    ring.flush();
    ring.flush();
    assert!(ring.is_empty());
}

#[test]
fn an_empty_block_changes_nothing() {
    let mut ring = ring();
    ring.push(&[], 0);
    assert!(ring.is_empty());
}

#[test]
fn mono_audio_is_measured_the_same_as_stereo() {
    let mut mono = PeakRing::new(30.0, TB, RATE, 1);
    mono.push(&vec![0.42f32; per_point()], 0);
    assert_eq!(mono.extract(i64::MIN, i64::MAX)[0].value, quantise(0.42));
}

#[test]
fn a_decoded_track_gets_one_point_per_step_like_a_recording() {
    let tenth_of_a_second = vec![0.0f32; RATE as usize / 10 * 2];

    assert_eq!(peaks_of(&tenth_of_a_second, RATE, 2), vec![0; 5]);
}

#[test]
fn the_loudest_sample_of_any_channel_sets_the_point() {
    let mut samples = vec![0.1f32; per_point() * 2 * 2];
    samples[3] = -0.9;

    assert_eq!(peaks_of(&samples, RATE, 2), vec![quantise(0.9), quantise(0.1)]);
}

#[test]
fn a_short_tail_still_shows_up() {
    let samples = vec![0.5f32; (per_point() + 10) * 2];

    assert_eq!(peaks_of(&samples, RATE, 2), vec![quantise(0.5), quantise(0.5)]);
}
