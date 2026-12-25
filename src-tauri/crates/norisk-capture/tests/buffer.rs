use norisk_capture::buffer::*;

#[test]
fn a_clip_plays_for_exactly_as_long_as_asked() {
    let mut buffer = RingBuffer::new(60.0, TB);
    fill(&mut buffer, 60 * 40, FPS * 2, 100);

    let newest = buffer.newest_pts();
    for seconds in [5.0f32, 10.0, 30.0] {
        let clip = buffer
            .extract_around(newest, seconds, 0.0)
            .expect("buffer holds enough");

        let played = clip.duration_seconds(TB);
        assert!(
            (played - seconds as f64).abs() < 0.05,
            "asked for {seconds}s, plays for {played:.2}s"
        );

        assert!(
            clip.stored_seconds(TB) >= played,
            "a clip cannot store less than it plays"
        );
        assert!(
            clip.packets[0].keyframe,
            "playback may start late, but the data must start on a keyframe"
        );
    }
}

#[test]
fn asking_for_more_than_the_buffer_holds_does_not_overstate_it() {
    let mut buffer = RingBuffer::new(60.0, TB);
    fill(&mut buffer, 60 * 5, FPS * 2, 100);

    let clip = buffer
        .extract_around(buffer.newest_pts(), 30.0, 0.0)
        .expect("something is buffered");

    assert_eq!(
        clip.playback_start_pts, clip.start_pts,
        "with nothing to skip, playback starts where the data does"
    );
    assert!(clip.duration_seconds(TB) <= 5.1);
}

const TB: i64 = 90_000;
const FPS: i64 = 60;
const TICKS_PER_FRAME: i64 = TB / FPS;

fn fill(buffer: &mut RingBuffer, frames: i64, gop: i64, bytes_per_frame: usize) {
    for i in 0..frames {
        let pts = i * TICKS_PER_FRAME;
        buffer.push(Packet {
            data: vec![0u8; bytes_per_frame].into(),
            pts,
            dts: pts,
            keyframe: i % gop == 0,
        });
    }
}

#[test]
fn packets_before_the_first_keyframe_are_discarded() {
    let mut buffer = RingBuffer::new(30.0, TB);
    for i in 0..5 {
        buffer.push(Packet {
            data: vec![0; 10].into(),
            pts: i,
            dts: i,
            keyframe: false,
        });
    }
    assert!(buffer.is_empty(), "undecodable packets must not be kept");
    assert_eq!(buffer.dropped_before_first_keyframe(), 5);
}

#[test]
fn the_window_bounds_what_is_kept() {
    let mut buffer = RingBuffer::new(10.0, TB);
    fill(&mut buffer, 3600, 120, 1000);

    let held = buffer.duration_seconds();
    assert!(
        held >= 10.0,
        "must hold at least the window, held {held:.1}s"
    );
    assert!(
        held <= 13.0,
        "must not grow far past the window, held {held:.1}s"
    );
}

#[test]
fn shrinking_the_window_drops_the_oldest_segments() {
    let mut buffer = RingBuffer::new(30.0, TB);
    fill(&mut buffer, 3600, 120, 1000);
    let before = buffer.duration_seconds();

    buffer.shrink_window(10.0);

    let after = buffer.duration_seconds();
    assert!(after < before, "shrinking must release footage, {before:.1}s -> {after:.1}s");
    assert!(after >= 10.0 && after <= 13.0, "held {after:.1}s against a 10s window");
}

#[test]
fn memory_stays_bounded_over_a_long_run() {
    let mut buffer = RingBuffer::new(30.0, TB);
    fill(&mut buffer, 36_000, 120, 41_000);

    let mb = buffer.bytes() as f64 / 1e6;
    assert!(
        mb < 110.0,
        "30 s at 20 Mbps should be around 75 MB, got {mb:.0} MB"
    );
    assert!(mb > 40.0, "buffer looks under-filled at {mb:.0} MB");
}

#[test]
fn a_clip_always_starts_on_a_keyframe() {
    let mut buffer = RingBuffer::new(30.0, TB);
    fill(&mut buffer, 1200, 120, 500);

    let from = 7 * TB + TICKS_PER_FRAME * 13;
    let clip = buffer.extract(from, from + 3 * TB).expect("clip");

    assert!(clip.packets[0].keyframe, "first packet must be a keyframe");
    assert!(
        clip.start_pts <= from,
        "clip must not start after the requested point"
    );
}

#[test]
fn a_clip_covers_the_requested_span() {
    let mut buffer = RingBuffer::new(30.0, TB);
    fill(&mut buffer, 1800, 120, 500);

    let event = 25 * TB;
    let clip = buffer.extract_around(event, 20.0, 0.0).expect("clip");

    let duration = clip.duration_seconds(TB);
    assert!(
        duration >= 20.0,
        "asked for 20 s of history, got {duration:.1}s"
    );
    assert!(
        duration <= 22.0,
        "start snapped back too far: {duration:.1}s"
    );
}

#[test]
fn asking_for_more_history_than_exists_returns_what_there_is() {
    let mut buffer = RingBuffer::new(30.0, TB);
    fill(&mut buffer, 300, 120, 500);

    let clip = buffer.extract_around(5 * TB, 30.0, 0.0).expect("clip");
    assert!(clip.packets[0].keyframe);
    assert!(clip.duration_seconds(TB) <= 5.1);
}

#[test]
fn an_empty_buffer_yields_no_clip() {
    let buffer = RingBuffer::new(30.0, TB);
    assert!(buffer.extract(0, TB).is_none());
    assert_eq!(buffer.duration_seconds(), 0.0);
}

#[test]
fn an_inverted_range_yields_no_clip() {
    let mut buffer = RingBuffer::new(30.0, TB);
    fill(&mut buffer, 600, 120, 500);
    assert!(buffer.extract(10 * TB, 2 * TB).is_none());
}

#[test]
fn packets_come_back_in_order_and_intact() {
    let mut buffer = RingBuffer::new(30.0, TB);
    for i in 0..600 {
        let pts = i * TICKS_PER_FRAME;
        buffer.push(Packet {
            data: vec![(i % 251) as u8; 32].into(),
            pts,
            dts: pts,
            keyframe: i % 120 == 0,
        });
    }

    let clip = buffer.extract(0, 10 * TB).expect("clip");
    assert!(
        clip.packets.windows(2).all(|w| w[0].pts <= w[1].pts),
        "packets must stay in presentation order"
    );
    assert_eq!(
        clip.bytes,
        clip.packets.iter().map(|p| p.len() as u64).sum::<u64>(),
        "byte count must match the packets returned"
    );
}

#[test]
fn a_shorter_gop_cuts_more_precisely() {
    let coarse = {
        let mut b = RingBuffer::new(30.0, TB);
        fill(&mut b, 1800, 240, 500);
        b.extract_around(25 * TB, 10.0, 0.0)
            .unwrap()
            .duration_seconds(TB)
    };
    let fine = {
        let mut b = RingBuffer::new(30.0, TB);
        fill(&mut b, 1800, 60, 500);
        b.extract_around(25 * TB, 10.0, 0.0)
            .unwrap()
            .duration_seconds(TB)
    };

    assert!(
        (fine - 10.0).abs() <= (coarse - 10.0).abs(),
        "a 1 s GOP ({fine:.2}s) should land closer to 10 s than a 4 s GOP ({coarse:.2}s)"
    );
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64
}

#[test]
fn the_end_of_a_clip_is_dated_by_its_last_frame_and_not_by_the_moment_of_saving() {
    let mut buffer = RingBuffer::new(60.0, TB);
    fill(&mut buffer, 60 * 20, FPS * 2, 100);
    let filled = now_ms();
    std::thread::sleep(std::time::Duration::from_millis(400));

    let whole = buffer.extract_around(buffer.newest_pts(), 10.0, 0.0).unwrap();
    let dated = buffer.recorded_until_ms(&whole).unwrap();
    assert!((dated - filled).abs() < 150, "off by {} ms", dated - filled);

    let earlier = buffer.extract_around(buffer.newest_pts() - 3 * TB, 5.0, 0.0).unwrap();
    let dated = buffer.recorded_until_ms(&earlier).unwrap();
    assert!((dated - (filled - 3_000)).abs() < 150, "off by {} ms", dated - filled + 3_000);
}
