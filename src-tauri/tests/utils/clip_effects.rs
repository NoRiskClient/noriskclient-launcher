use noriskclient_launcher_v3_lib::utils::clip_effects::*;

#[test]
fn a_fade_stays_between_nothing_and_three_seconds() {
    assert_eq!(fade(1.5), 1.5);
    assert_eq!(fade(-1.0), 0.0);
    assert_eq!(fade(60.0), 3.0);
    assert_eq!(fade(f64::NAN), 0.0);
    assert_eq!(fade(f64::INFINITY), 0.0);
}

fn zoom(start_seconds: f64, end_seconds: f64, factor: f64) -> norisk_ipc::ZoomSpan {
    norisk_ipc::ZoomSpan { start_seconds, end_seconds, factor, focus_x: 0.5, focus_y: 0.5 }
}

#[test]
fn zooms_end_up_in_order_inside_the_clip_and_never_overlap() {
    let tidy = tidy_zooms(vec![zoom(5.0, 90.0, 9.0), zoom(-2.0, 3.0, 2.0), zoom(2.0, 6.0, 3.0), zoom(4.0, 5.5, 2.0)], Some(10.0));
    let spans: Vec<_> = tidy.iter().map(|zoom| (zoom.start_seconds, zoom.end_seconds, zoom.factor)).collect();
    assert_eq!(spans, [(0.0, 3.0, 2.0), (3.0, 6.0, 3.0), (6.0, 10.0, 4.0)]);
}

#[test]
fn zooms_that_make_no_sense_are_left_out() {
    let zooms = vec![
        zoom(f64::NAN, 3.0, 2.0),
        zoom(1.0, f64::INFINITY, 2.0),
        zoom(3.0, 1.0, 2.0),
        zoom(1.0, 2.0, 1.0),
        zoom(1.0, 2.0, f64::NAN),
        zoom(20.0, 30.0, 2.0),
    ];
    assert!(tidy_zooms(zooms, Some(10.0)).is_empty());
    let odd = norisk_ipc::ZoomSpan { focus_x: f64::NAN, focus_y: 9.0, ..zoom(1.0, 2.0, 2.0) };
    let tidy = tidy_zooms(vec![odd], None);
    assert_eq!((tidy[0].focus_x, tidy[0].focus_y), (0.5, 1.0));
}

#[test]
fn speeds_stay_within_what_can_be_rendered() {
    let speed = |start_seconds, end_seconds, rate| norisk_ipc::SpeedSpan { start_seconds, end_seconds, rate };
    let speeds = vec![
        speed(6.0, 20.0, 9.0),
        speed(1.0, 3.0, 0.01),
        speed(2.0, 4.0, 0.5),
        speed(4.0, 5.0, 1.0),
        speed(4.0, 5.0, 0.0),
        speed(4.0, 5.0, f64::NAN),
        speed(4.0, f64::NAN, 0.5),
    ];
    assert_eq!(
        tidy_speeds(speeds, Some(10.0)),
        [speed(1.0, 3.0, 0.25), speed(3.0, 4.0, 0.5), speed(6.0, 10.0, 2.0)]
    );
}

#[test]
fn effects_of_one_kind_never_overlap_but_different_kinds_may() {
    use norisk_ipc::{EffectKind, EffectSpan};
    let effect = |start_seconds, end_seconds, kind, strength| EffectSpan { start_seconds, end_seconds, kind, strength };
    let tidy = tidy_effects(
        vec![
            effect(4.0, 30.0, EffectKind::Mono, 7.0),
            effect(1.0, 5.0, EffectKind::Mono, 0.5),
            effect(2.0, 6.0, EffectKind::Shake, 0.5),
            effect(6.0, 7.0, EffectKind::Shake, f64::NAN),
            effect(6.0, 7.0, EffectKind::Shake, 0.0),
            effect(f64::NAN, 7.0, EffectKind::Film, 0.5),
            effect(20.0, 30.0, EffectKind::Glitch, 0.5),
        ],
        Some(10.0),
    );
    assert_eq!(
        tidy,
        [
            effect(1.0, 5.0, EffectKind::Mono, 0.5),
            effect(5.0, 10.0, EffectKind::Mono, 1.0),
            effect(2.0, 6.0, EffectKind::Shake, 0.5),
        ]
    );
}

#[test]
fn transitions_have_a_usable_length_and_one_place_each() {
    use norisk_ipc::{Transition, TransitionKind};
    let transition = |at_seconds, seconds| Transition { at_seconds, kind: TransitionKind::Slide, seconds };
    let given = vec![
        transition(3.0, 90.0),
        transition(3.0, 1.0),
        transition(5.0, 0.01),
        transition(6.0, 0.0),
        transition(7.0, f64::INFINITY),
        transition(f64::NAN, 1.0),
        transition(-1.0, 1.0),
        transition(11.0, 1.0),
    ];
    assert_eq!(tidy_transitions(given, Some(10.0)), [transition(3.0, 2.0), transition(5.0, 0.1)]);
}
