use norisk_voice::jitter::{Frame, JitterBuffer};

fn audio(b: u8) -> Option<Frame> {
    Some(Frame::Audio(vec![b]))
}

#[test]
fn reorders_until_depth_is_reached() {
    let mut j = JitterBuffer::new(3, 16);
    assert!(j.push(2, vec![2]));
    assert_eq!(j.pop(), None);
    assert!(j.push(0, vec![0]));
    assert!(j.push(1, vec![1]));
    assert_eq!(j.pop(), audio(0));
    assert_eq!(j.pop(), audio(1));
    assert_eq!(j.pop(), audio(2));
}

#[test]
fn drops_late_and_duplicate_frames() {
    let mut j = JitterBuffer::new(1, 16);
    j.push(5, vec![5]);
    assert_eq!(j.pop(), audio(5));
    assert!(!j.push(4, vec![4]));
    assert!(!j.push(5, vec![5]));
    assert!(j.push(6, vec![6]));
    assert!(!j.push(6, vec![6]));
}

#[test]
fn gaps_become_lost_frames() {
    let mut j = JitterBuffer::new(1, 16);
    j.push(3, vec![3]);
    j.push(5, vec![5]);
    assert_eq!(j.pop(), audio(3));
    assert_eq!(j.pop(), Some(Frame::Lost));
    assert_eq!(j.pop(), audio(5));
}

#[test]
fn underrun_rebuffers() {
    let mut j = JitterBuffer::new(2, 16);
    j.push(0, vec![0]);
    j.push(1, vec![1]);
    assert_eq!(j.pop(), audio(0));
    assert_eq!(j.pop(), audio(1));
    assert_eq!(j.pop(), None);
    j.push(2, vec![2]);
    assert_eq!(j.pop(), None);
    j.push(3, vec![3]);
    assert_eq!(j.pop(), audio(2));
}

#[test]
fn overflow_skips_to_newest_frames() {
    let mut j = JitterBuffer::new(1, 4);
    for seq in 0..10 {
        j.push(seq, vec![seq as u8]);
    }
    assert_eq!(j.len(), 4);
    assert_eq!(j.pop(), audio(6));
}

#[test]
fn new_stream_after_big_jump_restarts() {
    let mut j = JitterBuffer::new(1, 16);
    j.push(0, vec![0]);
    assert_eq!(j.pop(), audio(0));
    j.push(1000, vec![9]);
    assert_eq!(j.pop(), audio(9));
}
