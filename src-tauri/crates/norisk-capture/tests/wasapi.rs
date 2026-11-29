#![cfg(windows)]

use norisk_capture::audio::wasapi::{
    fallback_for, pid_of_executable, root_process, span_100ns, AudioSource, StreamClock,
};

const RATE: u32 = 48_000;
const PACKET: usize = 480;

#[test]
fn a_missing_microphone_never_falls_back_to_desktop_audio() {
    assert_eq!(
        fallback_for(&AudioSource::Microphone(Some("gone".into()))),
        Some(AudioSource::Microphone(None))
    );
    assert_eq!(fallback_for(&AudioSource::Microphone(None)), None);
    assert_eq!(
        fallback_for(&AudioSource::Device("gone".into())),
        Some(AudioSource::DefaultDevice)
    );
    assert_eq!(fallback_for(&AudioSource::DefaultDevice), None);
}

fn step() -> i64 {
    span_100ns(PACKET, RATE)
}

#[test]
fn the_first_packet_lands_where_the_device_says() {
    let mut clock = StreamClock::default();
    assert_eq!(clock.place(12_345, PACKET, RATE, false), 12_345);
}

#[test]
fn jitter_in_the_device_reading_does_not_move_the_samples() {
    let mut clock = StreamClock::default();
    let start = 1_000_000;
    clock.place(start, PACKET, RATE, false);

    let wobble = [37, -12, 0, 39, -25, 4, -39, 18];
    for (i, off) in wobble.iter().enumerate() {
        let nominal = start + step() * (i as i64 + 1);
        let observed = nominal + off * 10_000_000 / RATE as i64;
        let placed = clock.place(observed, PACKET, RATE, false);
        assert_eq!(
            placed, nominal,
            "packet {i} was pulled off its position by the device's jitter",
        );
    }
    assert_eq!(clock.resynced(), 0, "jitter must not count as a resync");
}

#[test]
fn placements_leave_neither_hole_nor_overlap() {
    let mut clock = StreamClock::default();
    let start = 500_000;
    let mut previous_end = None;

    for i in 0..200 {
        let observed = start + step() * i + (i % 7) * 3_000 - 9_000;
        let at = clock.place(observed, PACKET, RATE, false);
        if let Some(end) = previous_end {
            assert_eq!(at, end, "packet {i} does not start where the last one ended");
        }
        previous_end = Some(at + step());
    }
}

#[test]
fn a_reading_far_from_the_count_is_believed() {
    let mut clock = StreamClock::default();
    clock.place(0, PACKET, RATE, false);

    let jumped = clock.place(5_000_000, PACKET, RATE, false);
    assert_eq!(jumped, 5_000_000);
    assert_eq!(clock.resynced(), 1);

    assert_eq!(clock.place(5_000_000 + step(), PACKET, RATE, false), 5_000_000 + step());
    assert_eq!(clock.resynced(), 1);
}

#[test]
fn admitted_packet_loss_is_believed_however_small() {
    let mut clock = StreamClock::default();
    clock.place(0, PACKET, RATE, false);

    let after = clock.place(step() + 50_000, PACKET, RATE, true);
    assert_eq!(after, step() + 50_000);
    assert_eq!(clock.resynced(), 1);
}

#[test]
fn slow_drift_is_corrected_rarely_rather_than_continuously() {
    let mut clock = StreamClock::default();
    clock.place(0, PACKET, RATE, false);

    let packets = 60 * 60 * RATE as i64 / PACKET as i64;
    let mut moved = 0;
    let mut previous_end = step();

    for i in 1..packets {
        let observed = step() * i + step() * i * 40 / 1_000_000;
        let at = clock.place(observed, PACKET, RATE, false);
        if at != previous_end {
            moved += 1;
        }
        previous_end = at + step();
    }

    assert_eq!(
        moved,
        clock.resynced(),
        "the stream may only jump where a resync was declared",
    );
    assert!(
        clock.resynced() <= 2,
        "an hour of ordinary drift should need at most a correction or two, not {}",
        clock.resynced(),
    );
    assert!(
        clock.resynced() >= 1,
        "drift has to be corrected eventually or audio walks away from video",
    );
}

#[test]
fn drift_below_the_threshold_is_ignored_entirely() {
    let mut clock = StreamClock::default();
    clock.place(0, PACKET, RATE, false);

    let packets = 10 * 60 * RATE as i64 / PACKET as i64;
    for i in 1..packets {
        let nominal = step() * i;
        let observed = nominal + nominal * 40 / 1_000_000;
        assert_eq!(
            clock.place(observed, PACKET, RATE, false),
            nominal,
            "packet {i} was moved by drift",
        );
    }
    assert_eq!(clock.resynced(), 0);
}

#[test]
fn injected_silence_is_counted_as_part_of_the_stream() {
    let mut clock = StreamClock::default();
    let at = clock.place(0, PACKET, RATE, false);

    let filler_start = at + step();
    clock.advance(filler_start, RATE as usize / 10, RATE);

    let expected = filler_start + span_100ns(RATE as usize / 10, RATE);
    assert_eq!(clock.place(expected + 5_000, PACKET, RATE, false), expected);
}

#[test]
fn this_test_binary_can_find_itself_by_name() {
    let own = std::env::current_exe().unwrap();
    let name = own.file_name().unwrap().to_string_lossy().to_string();

    assert_eq!(
        pid_of_executable(&name),
        Some(std::process::id()),
        "looking for {name} did not come back with our own pid",
    );
}

#[test]
fn the_name_is_matched_without_regard_to_case() {
    let own = std::env::current_exe().unwrap();
    let name = own.file_name().unwrap().to_string_lossy().to_uppercase();

    assert_eq!(pid_of_executable(&name), Some(std::process::id()));
}

#[test]
fn of_several_processes_with_the_same_name_the_one_that_started_the_others_wins() {
    let discord = [(4_120, 3_900), (4_200, 4_120), (5_010, 4_200), (6_000, 4_120)];
    assert_eq!(root_process(&discord), Some(4_120));

    let child_listed_first = [(5_010, 4_200), (4_200, 4_120), (4_120, 3_900)];
    assert_eq!(root_process(&child_listed_first), Some(4_120));

    assert_eq!(root_process(&[(77, 1)]), Some(77));
    assert_eq!(root_process(&[]), None);
}

#[test]
fn a_parent_loop_still_picks_a_process_instead_of_nothing() {
    assert_eq!(root_process(&[(10, 20), (20, 10)]), Some(10));
}

#[test]
fn nothing_and_nonsense_come_back_empty() {
    assert_eq!(pid_of_executable(""), None);
    assert_eq!(pid_of_executable("   "), None);
    assert_eq!(pid_of_executable("definitely-not-running-42.exe"), None);
}
