use noriskclient_launcher_v3_lib::utils::clip_effects::*;

#[test]
fn a_fade_stays_between_nothing_and_three_seconds() {
    assert_eq!(fade(1.5), 1.5);
    assert_eq!(fade(-1.0), 0.0);
    assert_eq!(fade(60.0), 3.0);
    assert_eq!(fade(f64::NAN), 0.0);
    assert_eq!(fade(f64::INFINITY), 0.0);
}
