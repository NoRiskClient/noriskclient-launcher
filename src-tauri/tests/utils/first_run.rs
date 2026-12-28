use noriskclient_launcher_v3_lib::config::skips_first_run;
use std::path::Path;

const OWN_DIRECTORY: &str = "/tmp/nrc-launcher";

#[test]
fn the_switch_skips_the_questions_in_a_development_directory() {
    assert!(skips_first_run(Some(Path::new(OWN_DIRECTORY)), Some("1")));
}

#[test]
fn the_switch_does_nothing_without_a_development_directory() {
    assert!(!skips_first_run(None, Some("1")));
}

#[test]
fn every_question_stays_when_the_switch_is_not_1() {
    for switch in [None, Some(""), Some("0"), Some("false")] {
        assert!(!skips_first_run(Some(Path::new(OWN_DIRECTORY)), switch), "{switch:?}");
    }
}
