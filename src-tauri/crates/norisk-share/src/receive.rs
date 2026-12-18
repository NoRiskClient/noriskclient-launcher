use std::io::{Error, ErrorKind, Result};
use std::net::{SocketAddr, UdpSocket};
use std::time::Duration;

#[cfg(not(windows))]
use polling::wait_readable;
#[cfg(windows)]
use signals::wait_readable;

#[cfg(not(windows))]
pub(crate) use polling::Waker;
#[cfg(windows)]
pub(crate) use signals::Waker;

pub(crate) struct Receiver {
    socket: UdpSocket,
    waker: Waker,
}

impl Receiver {
    pub(crate) fn new(socket: UdpSocket, waker: Waker) -> Result<Self> {
        waker.watch(&socket)?;
        Ok(Self { socket, waker })
    }

    pub(crate) fn socket(&self) -> &UdpSocket {
        &self.socket
    }

    pub(crate) fn receive(&self, buf: &mut [u8], wait: Duration) -> Result<Option<(usize, SocketAddr)>> {
        wait_readable(&self.socket, &self.waker, wait)?;
        match self.socket.recv_from(buf) {
            Ok(datagram) => Ok(Some(datagram)),
            Err(e) if is_harmless(&e) => Ok(None),
            Err(e) => Err(e),
        }
    }
}

fn is_harmless(e: &Error) -> bool {
    let kind = matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::ConnectionReset | ErrorKind::Interrupted);
    kind || cfg!(windows) && matches!(e.raw_os_error(), Some(MESSAGE_TOO_LONG | NETWORK_RESET))
}

const MESSAGE_TOO_LONG: i32 = 10040;
const NETWORK_RESET: i32 = 10052;

#[cfg(windows)]
mod signals {
    use std::io::{Error, Result};
    use std::net::UdpSocket;
    use std::os::windows::io::AsRawSocket;
    use std::sync::Arc;
    use std::time::Duration;

    use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_FAILED};
    use windows::Win32::Networking::WinSock::{WSAEventSelect, FD_READ, SOCKET, WSAEVENT};
    use windows::Win32::System::Threading::{CreateEventW, SetEvent, WaitForSingleObject};

    struct Signal(HANDLE);

    unsafe impl Send for Signal {}
    unsafe impl Sync for Signal {}

    impl Drop for Signal {
        fn drop(&mut self) {
            let _ = unsafe { CloseHandle(self.0) };
        }
    }

    #[derive(Clone)]
    pub(crate) struct Waker(Arc<Signal>);

    impl Default for Waker {
        fn default() -> Self {
            Self(Arc::new(Signal(unsafe { CreateEventW(None, false, false, None) }.unwrap_or_default())))
        }
    }

    impl Waker {
        pub(crate) fn wake(&self) {
            let _ = unsafe { SetEvent(self.0 .0) };
        }

        pub(super) fn watch(&self, socket: &UdpSocket) -> Result<()> {
            match unsafe { WSAEventSelect(SOCKET(socket.as_raw_socket() as usize), WSAEVENT(self.0 .0 .0 as _), FD_READ as i32) } {
                0 => Ok(()),
                _ => Err(Error::last_os_error()),
            }
        }
    }

    pub(super) fn wait_readable(_: &UdpSocket, waker: &Waker, wait: Duration) -> Result<()> {
        let millis = wait.as_micros().div_ceil(1000).min(i32::MAX as u128) as u32;
        match unsafe { WaitForSingleObject(waker.0 .0, millis) } {
            WAIT_FAILED => Err(Error::last_os_error()),
            _ => Ok(()),
        }
    }
}

#[cfg(not(windows))]
mod polling {
    use std::io::Result;
    use std::net::UdpSocket;
    use std::time::Duration;

    #[derive(Clone, Default)]
    pub(crate) struct Waker;

    impl Waker {
        pub(crate) fn wake(&self) {}

        pub(super) fn watch(&self, _: &UdpSocket) -> Result<()> {
            Ok(())
        }
    }

    pub(super) fn wait_readable(socket: &UdpSocket, _: &Waker, wait: Duration) -> Result<()> {
        socket.set_read_timeout(Some(wait))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::Ipv4Addr;
    use std::time::Instant;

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
        let (receiver, _, _sender) = pair();
        let waker = receiver.waker.clone();
        let started = Instant::now();
        let other = std::thread::spawn(move || waker.wake());
        assert_eq!(receiver.receive(&mut [0; 16], Duration::from_secs(5)).unwrap(), None);
        assert!(started.elapsed() < Duration::from_secs(1));
        other.join().unwrap();
    }
}
