#![cfg(target_os = "linux")]

use noriskclient_launcher_v3_lib::utils::webkit_video_linux::video_sink_is_broken;

#[test]
fn only_affected_webkit_and_gstreamer_pairs_skip_the_sink() {
    assert!(video_sink_is_broken((2, 52), (1, 28)));
    assert!(video_sink_is_broken((2, 50), (1, 30)));
    assert!(!video_sink_is_broken((2, 54), (1, 28)));
    assert!(!video_sink_is_broken((2, 52), (1, 26)));
}
