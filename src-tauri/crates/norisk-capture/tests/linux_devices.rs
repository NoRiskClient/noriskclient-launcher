#![cfg(target_os = "linux")]

use norisk_capture::linux::devices::list;

#[test]
#[ignore = "needs a running sound server"]
fn lists_outputs_and_microphones() {
    let devices = list().expect("device list");
    assert!(!devices.outputs.is_empty());
    assert!(devices.outputs.iter().filter(|device| device.is_default).count() <= 1);
    assert!(devices.microphones.iter().all(|device| !device.id.ends_with(".monitor")));
    for device in devices.outputs.iter().chain(&devices.microphones) {
        println!("{} | {} | default {}", device.id, device.name, device.is_default);
    }
}
