use std::io::{ErrorKind, Result};
use std::net::{SocketAddr, UdpSocket};
use std::time::Duration;

pub(crate) struct Receiver(UdpSocket);

impl Receiver {
    pub(crate) fn new(socket: UdpSocket) -> Result<Self> {
        socket.set_nonblocking(cfg!(windows))?;
        Ok(Self(socket))
    }

    pub(crate) fn socket(&self) -> &UdpSocket {
        &self.0
    }

    pub(crate) fn receive(&self, buf: &mut [u8], wait: Duration) -> Result<Option<(usize, SocketAddr)>> {
        if !wait_readable(&self.0, wait)? {
            return Ok(None);
        }
        match self.0.recv_from(buf) {
            Ok(datagram) => Ok(Some(datagram)),
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::ConnectionReset) => Ok(None),
            Err(e) => Err(e),
        }
    }
}

#[cfg(windows)]
fn wait_readable(socket: &UdpSocket, wait: Duration) -> Result<bool> {
    use std::os::windows::io::AsRawSocket;
    use windows::Win32::Networking::WinSock::{WSAPoll, POLLRDNORM, SOCKET, WSAPOLLFD};

    let mut polled = WSAPOLLFD { fd: SOCKET(socket.as_raw_socket() as usize), events: POLLRDNORM, ..Default::default() };
    let millis = wait.as_micros().div_ceil(1000).min(i32::MAX as u128) as i32;
    match unsafe { WSAPoll(&mut polled, 1, millis) } {
        ready if ready < 0 => Err(std::io::Error::last_os_error()),
        ready => Ok(ready > 0),
    }
}

#[cfg(not(windows))]
fn wait_readable(socket: &UdpSocket, wait: Duration) -> Result<bool> {
    socket.set_read_timeout(Some(wait))?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::Ipv4Addr;
    use std::time::Instant;

    fn pair() -> (Receiver, SocketAddr, UdpSocket) {
        let socket = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let address = socket.local_addr().unwrap();
        (Receiver::new(socket).unwrap(), address, UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap())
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
}
