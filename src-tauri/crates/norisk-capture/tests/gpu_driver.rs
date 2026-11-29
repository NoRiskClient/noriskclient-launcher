#![cfg(windows)]

use norisk_capture::capture::system::*;

fn umd(parts: [u64; 4]) -> u64 {
    (parts[0] << 48) | (parts[1] << 32) | (parts[2] << 16) | parts[3]
}

#[test]
fn an_nvidia_driver_is_shown_the_way_nvidia_names_it() {
    assert_eq!(driver_version(umd([32, 0, 15, 9597]), NVIDIA), "32.0.15.9597 (595.97)");
    assert_eq!(driver_version(umd([31, 0, 15, 5222]), NVIDIA), "31.0.15.5222 (552.22)");
    assert_eq!(driver_version(umd([32, 0, 15, 7005]), NVIDIA), "32.0.15.7005 (570.05)");
}

#[test]
fn other_drivers_keep_their_plain_version() {
    assert_eq!(driver_version(umd([31, 0, 24033, 1003]), 0x1002), "31.0.24033.1003");
}
