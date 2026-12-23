use nrc_voice::share::{replace_watch, watched_frames};

#[test]
fn stopping_an_unknown_sharer_is_harmless() {
    assert!(replace_watch("nobody", None));
    assert!(watched_frames("nobody").is_none());
}
