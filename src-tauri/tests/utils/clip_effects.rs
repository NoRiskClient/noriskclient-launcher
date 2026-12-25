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
