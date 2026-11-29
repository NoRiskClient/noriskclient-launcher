#![cfg(windows)]

use norisk_capture::capture::hook::session::*;
use norisk_capture::capture::hook::info::names;

const HZ_30: u64 = 333_333;
const HZ_60: u64 = 166_666;

#[test]
fn object_names_carry_the_pid() {
    assert_eq!(
        with_pid(names::SHMEM_HOOK_INFO, 1234),
        "CaptureHook_HookInfo1234"
    );
    assert_eq!(
        with_pid(names::WINDOW_HOOK_KEEPALIVE, 40116),
        "CaptureHook_KeepAlive40116"
    );
}

#[test]
fn an_unthrottled_hook_stays_unthrottled_so_every_present_is_published() {
    assert_eq!(cooperative_interval(0, 60), 0);
    assert_eq!(cooperative_interval(0, 30), 0);
}

#[test]
fn a_capturer_already_asking_for_more_frames_is_not_slowed_down() {
    assert_eq!(cooperative_interval(HZ_60, 30), HZ_60);
}

#[test]
fn a_capturer_asking_for_fewer_frames_is_sped_up_to_what_we_need() {
    assert_eq!(cooperative_interval(HZ_30, 60), HZ_60);
}

#[test]
fn a_nonsensical_rate_does_not_divide_by_zero() {
    assert_eq!(cooperative_interval(0, 0), 0);
    assert_eq!(cooperative_interval(HZ_60, 0), HZ_60);
}
