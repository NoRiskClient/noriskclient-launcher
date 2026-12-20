use norisk_share::{Frame, LatestFrame, MAX_HEIGHT, MAX_WIDTH};

fn frame(width: u32, height: u32, value: u8) -> Frame {
    let mut frame = Frame::default();
    assert!(frame.fill(width, height, |rgba| rgba.fill(value)));
    frame
}

#[test]
fn the_reader_sees_the_newest_frame_once() {
    let latest = LatestFrame::default();
    assert_eq!(latest.read(0, |f| f.sequence), None);
    let mut back = frame(2, 1, 1);
    latest.publish(&mut back);
    let mut back = frame(2, 1, 2);
    latest.publish(&mut back);
    assert_eq!(latest.read(0, |f| (f.sequence, f.rgba[0], f.width)), Some((2, 2, 2)));
    assert_eq!(latest.read(2, |f| f.sequence), None, "nothing new");
    let mut back = frame(1, 1, 3);
    latest.publish(&mut back);
    assert_eq!(latest.read(2, |f| (f.sequence, f.rgba.len())), Some((3, 4)));
}

#[test]
fn frames_larger_than_4k_are_refused() {
    let mut frame = Frame::default();
    assert!(frame.fill(MAX_WIDTH, MAX_HEIGHT, |_| {}));
    assert!(!frame.fill(MAX_WIDTH + 1, 1, |_| {}));
    assert!(!frame.fill(1, MAX_HEIGHT + 1, |_| {}));
    assert!(!frame.fill(40_000, 40_000, |_| panic!("not filled")));
}
