use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use std::time::{Duration, Instant};

use norisk_share::test_api::{Receiver, Waker};

fn pair() -> (Receiver, SocketAddr, UdpSocket) {
    let socket = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let address = socket.local_addr().unwrap();
    (Receiver::new(socket, Waker::default()).unwrap(), address, UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap())
}

#[test]
fn a_waiting_datagram_is_returned_with_its_sender() {
    let (receiver, address, sender) = pair();
    sender.send_to(b"hello", address).unwrap();
    let mut buf = [0; 16];
    let received = receiver.receive(&mut buf, Duration::from_secs(5)).unwrap();
    assert_eq!(received, Some((5, sender.local_addr().unwrap())));
    assert_eq!(&buf[..5], b"hello");
}

#[test]
fn silence_ends_after_the_wait() {
    let (receiver, _, _sender) = pair();
    let started = Instant::now();
    assert_eq!(receiver.receive(&mut [0; 16], Duration::from_millis(30)).unwrap(), None);
    assert!(started.elapsed() >= Duration::from_millis(15));
}

#[test]
fn an_unreachable_peer_does_not_end_receiving() {
    let (receiver, address, sender) = pair();
    let closed = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap().local_addr().unwrap();
    receiver.socket().send_to(b"x", closed).unwrap();
    assert_eq!(receiver.receive(&mut [0; 16], Duration::from_millis(50)).unwrap(), None);
    sender.send_to(b"still", address).unwrap();
    assert!(receiver.receive(&mut [0; 16], Duration::from_secs(5)).unwrap().is_some());
}

#[test]
fn every_queued_datagram_is_received_after_one_signal() {
    let (receiver, address, sender) = pair();
    for number in 0..20u8 {
        sender.send_to(&[number], address).unwrap();
    }
    let mut buf = [0; 16];
    for number in 0..20u8 {
        assert!(receiver.receive(&mut buf, Duration::from_secs(5)).unwrap().is_some());
        assert_eq!(buf[0], number);
    }
}

#[test]
fn an_oversized_datagram_is_skipped() {
    let (receiver, address, sender) = pair();
    sender.send_to(&[1; 64], address).unwrap();
    sender.send_to(b"fits", address).unwrap();
    let mut buf = [0; 16];
    let next = std::iter::repeat_with(|| receiver.receive(&mut buf, Duration::from_secs(5)).unwrap()).take(2).flatten().last();
    assert_eq!(next.map(|(length, _)| length), Some(4));
    assert_eq!(&buf[..4], b"fits");
}

#[cfg(windows)]
#[test]
fn a_waker_ends_the_wait_at_once() {
    let waker = Waker::default();
    let receiver = Receiver::new(UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap(), waker.clone()).unwrap();
    let started = Instant::now();
    let other = std::thread::spawn(move || waker.wake());
    assert_eq!(receiver.receive(&mut [0; 16], Duration::from_secs(5)).unwrap(), None);
    assert!(started.elapsed() < Duration::from_secs(1));
    other.join().unwrap();
}
