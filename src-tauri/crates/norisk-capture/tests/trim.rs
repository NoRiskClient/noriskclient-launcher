#![cfg(any(windows, target_os = "linux"))]

use norisk_capture::trim::*;
use norisk_capture::buffer::Packet;
use norisk_capture::av::TIME_BASE_DEN;
use norisk_capture::writer::AudioTrack;
use norisk_capture::writer::TrackInfo;
use norisk_ipc::ClipCodec;

fn frame(pts: i64, keyframe: bool) -> Packet {
    Packet {
        data: vec![0; 10].into(),
        pts,
        dts: pts,
        keyframe,
    }
}

fn ten_seconds() -> Vec<Packet> {
    (0..600)
        .map(|i| {
            let pts = i * (TIME_BASE_DEN as i64 / 60);
            frame(pts, i % 120 == 0)
        })
        .collect()
}

#[test]
fn a_later_picture_start_still_begins_on_a_keyframe() {
    let packets = ten_seconds();
    let second = TIME_BASE_DEN as i64;
    let begin = keyframe_at_or_before(&packets, 0, 0);

    let (start, end) = picture_window(Some(5.0), None, 0, 0, 10 * second);
    let video = windowed_video(&packets, begin, start, end);

    assert!(video[0].keyframe, "the picture would decode into mush");
    assert_eq!(
        video[0].pts,
        4 * second,
        "5 s should fall back to the keyframe at 4 s, exactly as the clip's own start does"
    );
}

#[test]
fn a_later_picture_start_never_reaches_back_past_the_cut() {
    let packets = ten_seconds();
    let second = TIME_BASE_DEN as i64;
    let want_start = 6 * second;
    let begin = keyframe_at_or_before(&packets, want_start, 0);

    let (start, end) = picture_window(Some(7.0), None, 0, want_start, 10 * second);
    let video = windowed_video(&packets, begin, start, end);

    assert_eq!(
        video[0].pts, begin,
        "with no keyframe of its own to land on, the picture keeps the cut's first frame"
    );
    assert!(video.iter().all(|p| p.pts >= begin));
}

#[test]
fn the_end_keeps_the_b_frames_shown_before_it() {
    let tick = TIME_BASE_DEN as i64 / 60;
    let at = |frame: i64, keyframe: bool| Packet {
        data: vec![0; 10].into(),
        pts: frame * tick,
        dts: frame * tick,
        keyframe,
    };
    let decode_order = vec![
        at(0, true),
        at(3, false),
        at(1, false),
        at(2, false),
        at(6, false),
        at(4, false),
        at(5, false),
    ];

    let video = windowed_video(&decode_order, 0, 0, 5 * tick);
    let mut shown: Vec<i64> = video.iter().map(|p| p.pts / tick).collect();
    shown.sort();

    assert_eq!(shown, vec![0, 1, 2, 3, 4, 5, 6], "frames 4 and 5 need frame 6 to decode");
}

#[test]
fn an_earlier_picture_end_drops_the_frames_after_it() {
    let packets = ten_seconds();
    let second = TIME_BASE_DEN as i64;

    let (start, end) = picture_window(None, Some(3.0), 0, 0, 10 * second);
    let video = windowed_video(&packets, 0, start, end);

    assert_eq!(video.last().unwrap().pts, 3 * second);
    assert!(video.len() < packets.len());
}

#[test]
fn a_picture_window_wider_than_the_cut_is_clamped_rather_than_resurrecting_frames() {
    let packets = ten_seconds();
    let second = TIME_BASE_DEN as i64;
    let (want_start, want_end) = (4 * second, 6 * second);
    let begin = keyframe_at_or_before(&packets, want_start, 0);

    let (start, end) = picture_window(Some(-100.0), Some(100.0), 0, want_start, want_end);
    let greedy = windowed_video(&packets, begin, start, end);

    assert!(greedy.iter().all(|p| p.pts >= begin && p.pts <= want_end));
}

#[test]
fn a_picture_window_that_makes_no_sense_falls_back_to_the_cut() {
    let second = TIME_BASE_DEN as i64;
    let (want_start, want_end) = (second, 8 * second);

    for nonsense in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert_eq!(
            picture_window(Some(nonsense), Some(nonsense), 0, want_start, want_end),
            (want_start, want_end),
            "{nonsense} should count as no picture window at all"
        );
    }

    let (start, end) = picture_window(Some(6.0), Some(2.0), 0, want_start, want_end);
    assert!(end >= start, "a backwards window must not end before it starts");
}

#[test]
fn a_picture_window_is_measured_from_the_same_place_as_the_cut_and_the_tracks() {
    let second = TIME_BASE_DEN as i64;
    let origin = 5 * second;

    assert_eq!(
        picture_window(Some(2.0), Some(3.0), origin, origin, origin + 10 * second),
        (origin + 2 * second, origin + 3 * second)
    );
}

#[test]
fn sound_that_outlasts_the_picture_still_sets_how_long_the_clip_runs() {
    let second = TIME_BASE_DEN as i64;
    let video: Vec<Packet> = (0..4).map(|i| frame(i * second, i == 0)).collect();
    let track = AudioTrack {
        sample_rate: 48_000,
        channels: 2,
        extradata: vec![0x12, 0x10],
        packets: (0..9).map(|i| frame(i * second, true)).collect(),
        label: "Mix".to_string(),
    };

    assert_eq!(furthest_pts(&video, &[track.clone()], 0), 8 * second);
    assert_eq!(furthest_pts(&video, &[], 0), 3 * second);
    assert_eq!(furthest_pts(&[], &[], 7 * second), 7 * second);

    let reordered: Vec<Packet> = [0, 3, 1, 2].iter().map(|&i| frame(i * second, i == 0)).collect();
    assert_eq!(
        furthest_pts(&reordered, &[], 0),
        3 * second,
        "a frame shown last but decoded earlier still sets the end",
    );
}

#[test]
fn a_picture_window_on_its_own_leaves_the_recorded_mix_alone() {
    let packets = ten_seconds();
    let second = TIME_BASE_DEN as i64;
    let audio = vec![source("Mix", 10), source("Game", 10)];

    let built = build_audio(&audio, &[]).unwrap();
    let (start, end) = picture_window(Some(2.0), Some(6.0), 0, 0, 10 * second);
    let video = windowed_video(&packets, 0, start, end);

    assert_eq!(
        built[0].packets, audio[0].packets,
        "a picture-only window must not send the sound through the mixer"
    );
    assert!(
        !built[0].packets.is_empty(),
        "a picture-only window must not throw the sound away"
    );
    assert!(video.len() < packets.len(), "the picture was not narrowed at all");
}

fn source(label: &str, packets: usize) -> AudioSource {
    AudioSource {
        format: AudioFormat {
            sample_rate: 48_000,
            channels: 2,
            extradata: vec![0x12, 0x10],
            label: label.to_string(),
        },
        packets: (0..packets as i64).map(|i| frame(i * 1_920, true)).collect(),
        quiet: Vec::new(),
    }
}

fn level(stream: u32, volume: u32) -> norisk_ipc::TrackLevel {
    norisk_ipc::TrackLevel {
        stream,
        volume,
        offset_seconds: 0.0,
        start_seconds: None,
        end_seconds: None,
    }
}

fn offset(stream: u32, offset_seconds: f64) -> norisk_ipc::TrackLevel {
    norisk_ipc::TrackLevel {
        offset_seconds,
        ..level(stream, 100)
    }
}

fn window(stream: u32, start: Option<f64>, end: Option<f64>) -> norisk_ipc::TrackLevel {
    norisk_ipc::TrackLevel {
        start_seconds: start,
        end_seconds: end,
        ..level(stream, 100)
    }
}

const PACKET: i64 = 1_920;

#[test]
fn a_silenced_stretch_goes_quiet_with_soft_edges_and_leaves_the_rest_alone() {
    let channels = 2;
    let frames = 4_000;
    let mut samples = vec![0.5f32; frames * channels];

    silence(&mut samples, channels, 1_000, 3_000);

    let at = |frame: usize| samples[frame * channels];
    assert_eq!(at(999), 0.5, "sound before the stretch changed");
    assert_eq!(at(3_000), 0.5, "sound after the stretch changed");
    assert_eq!(at(2_000), 0.0, "the middle of the stretch is not silent");
    assert!(at(1_000) > 0.0 && at(1_000) < 0.5, "the stretch starts with a hard click");
    assert!(at(2_999) > 0.0 && at(2_999) < 0.5, "the stretch ends with a hard click");
    assert!(
        (1_000..1_240).all(|frame| at(frame) >= at(frame + 1)),
        "the fade out is not a steady slope",
    );
    assert!(samples.chunks(channels).all(|frame| frame[0] == frame[1]), "the channels drifted apart");
}

#[test]
fn silencing_past_the_end_or_backwards_does_not_panic() {
    let mut samples = vec![0.5f32; 100];

    silence(&mut samples, 2, 40, 10_000);
    assert!(samples[..80].iter().all(|s| *s == 0.5));

    let before = samples.clone();
    silence(&mut samples, 2, 30, 10);
    silence(&mut samples, 0, 0, 10);
    assert_eq!(samples.len(), before.len());
}

fn as_seconds(ticks: i64) -> f64 {
    ticks as f64 / TIME_BASE_DEN as f64
}

#[test]
fn a_zero_offset_leaves_the_packets_exactly_where_no_offset_leaves_them() {
    let sources = vec![source("Mix", 10), source("Game", 10)];
    let end = 9 * PACKET;

    let without = windowed_audio(&sources, &[], 0, 0, end);
    let zero = windowed_audio(&sources, &[offset(0, 0.0), offset(1, 0.0)], 0, 0, end);

    for (index, (a, b)) in without.iter().zip(&zero).enumerate() {
        assert_eq!(a.packets, b.packets, "track {index} moved");
        assert_eq!(a.packets, sources[index].packets, "track {index} was rewritten");
    }
}

#[test]
fn a_positive_offset_moves_that_track_later_by_the_ticks_it_asks_for() {
    let sources = vec![source("Mix", 10)];

    let shifted = windowed_audio(&sources, &[offset(0, 0.25)], 0, 0, 100 * PACKET);

    let ticks = TIME_BASE_DEN as i64 / 4;
    assert_eq!(shifted[0].packets[0].pts, sources[0].packets[0].pts + ticks);
    assert_eq!(shifted[0].packets[0].dts, sources[0].packets[0].dts + ticks);
}

#[test]
fn a_negative_offset_never_emits_a_timestamp_before_the_cut() {
    let begin = 0;
    let sources = vec![source("Mix", 10)];

    let shifted = windowed_audio(&sources, &[offset(0, -0.05)], 0, begin, 9 * PACKET);

    assert!(!shifted[0].packets.is_empty(), "the whole track was thrown away");
    assert!(
        shifted[0]
            .packets
            .iter()
            .all(|p| p.pts >= begin && p.dts >= begin),
        "a packet landed before the start of the cut"
    );
}

#[test]
fn an_offset_moves_only_the_track_it_names() {
    let sources = vec![source("Mix", 10), source("Game", 10), source("Microphone", 10)];
    let end = 100 * PACKET;

    let shifted = windowed_audio(&sources, &[offset(1, 0.1)], 0, 0, end);

    assert_eq!(shifted[0].packets, sources[0].packets);
    assert_eq!(shifted[2].packets, sources[2].packets);
    assert_eq!(
        shifted[1].packets[0].pts,
        sources[1].packets[0].pts + TIME_BASE_DEN as i64 / 10
    );
}

#[test]
fn an_offset_bigger_than_the_clip_empties_that_track_rather_than_panicking() {
    let sources = vec![source("Mix", 10)];
    let end = 9 * PACKET;

    for seconds in [600.0, -600.0, f64::MAX, f64::MIN] {
        let shifted = windowed_audio(&sources, &[offset(0, seconds)], 0, 0, end);
        assert!(
            shifted[0].packets.is_empty(),
            "{seconds} should push the whole track out of the range"
        );
    }
}

#[test]
fn an_offset_that_runs_past_the_end_is_cut_instead_of_growing_the_file() {
    let sources = vec![source("Mix", 10)];
    let end = 9 * PACKET;

    let kept = windowed_audio(&sources, &[offset(0, 0.0)], 0, 0, end)[0].packets.len();
    let shifted = windowed_audio(&sources, &[offset(0, as_seconds(PACKET * 3))], 0, 0, end);

    assert_eq!(shifted[0].packets.len(), kept - 3);
    assert!(shifted[0].packets.iter().all(|p| p.pts <= end));
}

#[test]
fn a_track_with_no_window_of_its_own_follows_the_clip() {
    let sources = vec![source("Mix", 10), source("Game", 10)];
    let end = 9 * PACKET;

    let without = windowed_audio(&sources, &[], 0, 0, end);
    let empty_window = windowed_audio(
        &sources,
        &[window(0, None, None), window(1, None, None)],
        0,
        0,
        end,
    );

    for (index, (a, b)) in without.iter().zip(&empty_window).enumerate() {
        assert_eq!(a.packets, b.packets, "track {index} moved");
        assert_eq!(
            a.packets, sources[index].packets,
            "track {index} was rewritten"
        );
    }
}

#[test]
fn a_later_start_of_its_own_drops_that_tracks_earlier_packets() {
    let sources = vec![source("Mix", 10)];
    let end = 9 * PACKET;

    let cut = windowed_audio(
        &sources,
        &[window(0, Some(as_seconds(3 * PACKET)), None)],
        0,
        0,
        end,
    );

    assert_eq!(cut[0].packets.as_slice(), &sources[0].packets[3..]);
}

#[test]
fn an_earlier_end_of_its_own_drops_that_tracks_later_packets() {
    let sources = vec![source("Mix", 10)];
    let end = 9 * PACKET;

    let cut = windowed_audio(
        &sources,
        &[window(0, None, Some(as_seconds(5 * PACKET)))],
        0,
        0,
        end,
    );

    assert_eq!(cut[0].packets.as_slice(), &sources[0].packets[..=5]);
}

#[test]
fn a_window_wider_than_the_clip_is_clamped_rather_than_resurrecting_audio() {
    let sources = vec![source("Mix", 10)];
    let (begin, end) = (2 * PACKET, 6 * PACKET);

    let clip = windowed_audio(&sources, &[], 0, begin, end);
    let greedy = windowed_audio(&sources, &[window(0, Some(-100.0), Some(100.0))], 0, begin, end);

    assert_eq!(greedy[0].packets, clip[0].packets);
    assert!(greedy[0].packets.iter().all(|p| p.pts >= begin && p.pts <= end));
}

#[test]
fn a_window_on_one_track_leaves_the_other_tracks_alone() {
    let sources = vec![source("Mix", 10), source("Game", 10), source("Microphone", 10)];
    let end = 9 * PACKET;

    let cut = windowed_audio(
        &sources,
        &[window(1, Some(as_seconds(4 * PACKET)), Some(as_seconds(6 * PACKET)))],
        0,
        0,
        end,
    );

    assert_eq!(cut[0].packets, sources[0].packets);
    assert_eq!(cut[2].packets, sources[2].packets);
    assert_eq!(cut[1].packets.as_slice(), &sources[1].packets[4..=6]);
}

#[test]
fn a_window_that_makes_no_sense_empties_the_track_rather_than_panicking() {
    let sources = vec![source("Mix", 10)];
    let end = 9 * PACKET;

    let backwards = windowed_audio(
        &sources,
        &[window(0, Some(as_seconds(8 * PACKET)), Some(as_seconds(2 * PACKET)))],
        0,
        0,
        end,
    );
    assert!(backwards[0].packets.is_empty());

    let enormous = windowed_audio(
        &sources,
        &[window(0, Some(f64::MAX), Some(f64::MIN))],
        0,
        0,
        end,
    );
    assert!(enormous[0].packets.is_empty());

    for nonsense in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let ignored = windowed_audio(
            &sources,
            &[window(0, Some(nonsense), Some(nonsense))],
            0,
            0,
            end,
        );
        assert_eq!(
            ignored[0].packets, sources[0].packets,
            "{nonsense} should count as no window at all"
        );
    }
}

#[test]
fn a_window_is_read_in_the_finished_clip_so_it_measures_the_track_after_its_shift() {
    let sources = vec![source("Mix", 10)];
    let end = 9 * PACKET;

    let both = windowed_audio(
        &sources,
        &[norisk_ipc::TrackLevel {
            offset_seconds: as_seconds(2 * PACKET),
            start_seconds: Some(as_seconds(4 * PACKET)),
            end_seconds: None,
            ..level(0, 100)
        }],
        0,
        0,
        end,
    );

    assert_eq!(both[0].packets.len(), 6);
    assert_eq!(both[0].packets[0].pts, 4 * PACKET);
    assert_eq!(both[0].packets[0].dts, 4 * PACKET);
    assert!(both[0].packets.iter().all(|p| p.pts >= 0 && p.pts <= end));
}

#[test]
fn leaving_the_faders_alone_copies_the_recorded_mix() {
    let audio = vec![source("Mix", 10), source("Game", 10), source("Microphone", 10)];

    let built = build_audio(&audio, &[]).unwrap();

    assert_eq!(built.len(), 1, "a trimmed clip carries one audio track");
    assert_eq!(built[0].label, "Mix");
    assert_eq!(
        built[0].packets, audio[0].packets,
        "an untouched balance must not be re-encoded: the packets should be              the recorded ones, byte for byte"
    );
}

#[test]
fn levels_all_at_a_hundred_are_not_a_change() {
    let audio = vec![source("Mix", 10), source("Game", 10), source("Microphone", 10)];

    let built = build_audio(&audio, &[level(1, 100), level(2, 100)]).unwrap();

    assert_eq!(built[0].packets, audio[0].packets, "nothing was moved");
}

#[test]
fn a_clip_without_separate_tracks_keeps_its_mix_rather_than_failing() {
    let audio = vec![source("Mix", 10)];

    let built = build_audio(&audio, &[level(1, 0)]).unwrap();

    assert_eq!(built.len(), 1);
    assert_eq!(built[0].packets, audio[0].packets);
}

#[test]
fn turning_every_track_down_leaves_no_sound_instead_of_the_recorded_mix() {
    let audio = vec![source("Mix", 10), source("Game", 10), source("Microphone", 10)];

    let built = build_audio(&audio, &[level(1, 0), level(2, 0)]).unwrap();

    assert!(built.is_empty(), "the recorded mix still carries the muted tracks");
}

#[test]
fn a_mix_that_cannot_be_rebuilt_fails_instead_of_bringing_muted_tracks_back() {
    let audio = vec![source("Mix", 10), source("Game", 10), source("Microphone", 10)];

    assert!(build_audio(&audio, &[level(1, 50), level(2, 0)]).is_err());
}

#[test]
fn a_silent_clip_stays_silent() {
    assert!(build_audio(&[], &[level(1, 50)]).unwrap().is_empty());
    assert!(build_audio(&[], &[]).unwrap().is_empty());
}

#[test]
fn a_track_the_range_missed_is_left_out_entirely() {
    let audio = vec![source("Mix", 0)];
    assert!(build_audio(&audio, &[]).unwrap().is_empty());
}

#[test]
fn a_range_too_short_to_keep_is_refused() {
    assert!(usable_range(1.0, 1.2, 10.0).is_err());
    assert!(usable_range(1.0, 2.0, 10.0).is_ok());
}

#[test]
fn a_range_past_the_end_is_clamped() {
    assert_eq!(usable_range(2.0, 99.0, 10.0).unwrap(), (2.0, 10.0));
    assert_eq!(usable_range(-5.0, 4.0, 10.0).unwrap(), (0.0, 4.0));
}

#[test]
fn a_range_that_is_not_a_number_is_refused() {
    assert!(usable_range(f64::NAN, 5.0, 10.0).is_err());
    assert!(usable_range(0.0, f64::NAN, 10.0).is_err());
    assert!(usable_range(0.0, f64::INFINITY, 10.0).is_err());
}

#[test]
fn a_clip_with_lead_in_is_measured_from_where_it_plays() {
    let second = TIME_BASE_DEN as i64;

    let clip = SourceClip {
        track: TrackInfo {
            width: 1920,
            height: 1080,
            fps: 60,
            time_base_den: second,
            codec: ClipCodec::H264,
            extradata: vec![0; 4],
        },
        video: (-60..420)
            .map(|i| frame(i * second / 60, i % 120 == 0))
            .collect(),
        audio: Vec::new(),
        first_pts: 0,
    };

    assert!(
        (clip.duration_seconds() - 7.0).abs() < 0.05,
        "seven seconds play, not the eight that are stored — got {:.2}",
        clip.duration_seconds()
    );
}
