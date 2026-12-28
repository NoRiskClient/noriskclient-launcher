#![cfg(target_os = "linux")]

use norisk_frameshm::{remove_orphans, FrameShm};

fn unique(label: &str) -> String {
    format!("/nrc-frameshm-test-{label}-{}", std::process::id())
}

#[test]
fn a_producer_notices_when_the_engine_drops_its_buffer() {
    let name = unique("drop");
    let engine = FrameShm::create(&name, 4096).unwrap();
    let game = FrameShm::open(&name).unwrap();
    assert!(game.consumer_alive());

    drop(engine);

    assert!(!game.consumer_alive());
}

#[test]
fn a_producer_can_reconnect_to_a_rebuilt_buffer_under_the_same_name() {
    let name = unique("rebuild");
    let first = FrameShm::create(&name, 4096).unwrap();
    let game = FrameShm::open(&name).unwrap();
    drop(first);
    let second = FrameShm::create(&name, 8192).unwrap();

    assert!(!game.consumer_alive());
    let reopened = FrameShm::open(&name).unwrap();
    assert!(reopened.consumer_alive());
    assert_eq!(reopened.slot_capacity(), second.slot_capacity());
}

#[test]
fn buffers_of_finished_games_are_removed_but_live_ones_stay() {
    let live_pid = std::process::id();
    let dead_pid = 4_194_400 + live_pid % 1000;
    let name_of = |pid: u32| format!("/nrc-frameshm-orphan-{}-{pid}", live_pid);
    let live = FrameShm::create(&name_of(live_pid), 4096).unwrap();
    let dead = FrameShm::create(&name_of(dead_pid), 4096).unwrap();
    std::mem::forget(dead);

    remove_orphans(name_of);

    assert!(FrameShm::open(&name_of(live_pid)).is_ok());
    assert!(FrameShm::open(&name_of(dead_pid)).is_err());
    drop(live);
}
