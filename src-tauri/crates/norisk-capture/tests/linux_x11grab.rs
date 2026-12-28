#![cfg(target_os = "linux")]

use norisk_capture::linux::x11grab::{pick, Output, Region};

fn output(name: &str, edid: &[u8], x: i32) -> Output {
    Output { name: name.into(), edid: edid.to_vec(), region: Region { x, y: 0, width: 1920, height: 1080 } }
}

#[test]
fn matches_outputs_by_edid_before_name() {
    let outputs = [output("DisplayPort-0", b"left", 0), output("HDMI-A-0", b"right", 1920)];
    assert_eq!(pick(&outputs, "HDMI-A-1", Some(b"right")).map(|r| r.x), Some(1920));
    assert_eq!(pick(&outputs, "DisplayPort-0", None).map(|r| r.x), Some(0));
    assert_eq!(pick(&outputs, "DP-3", Some(b"unknown")), None);
    assert_eq!(pick(&outputs[..1], "DP-3", None).map(|r| r.x), Some(0));
}
