use std::io::{Error, ErrorKind, Result};
use std::net::{SocketAddr, UdpSocket};
use std::time::Duration;

#[cfg(not(windows))]
use polling::wait_readable;
#[cfg(windows)]
use signals::wait_readable;

#[cfg(not(windows))]
pub use polling::Waker;
#[cfg(windows)]
pub use signals::Waker;

pub struct Receiver {
    socket: UdpSocket,
    waker: Waker,
}

impl Receiver {
    pub fn new(socket: UdpSocket, waker: Waker) -> Result<Self> {
        waker.watch(&socket)?;
        Ok(Self { socket, waker })
    }

    pub fn socket(&self) -> &UdpSocket {
        &self.socket
    }

    pub fn receive(&self, buf: &mut [u8], wait: Duration) -> Result<Option<(usize, SocketAddr)>> {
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
    pub struct Waker(Arc<Signal>);

    impl Default for Waker {
        fn default() -> Self {
            Self(Arc::new(Signal(unsafe { CreateEventW(None, false, false, None) }.unwrap_or_default())))
        }
    }

    impl Waker {
        pub fn wake(&self) {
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

    const SHORTEST_TIMEOUT: Duration = Duration::from_millis(1);

    #[derive(Clone, Default)]
    pub struct Waker;

    impl Waker {
        pub fn wake(&self) {}

        pub(super) fn watch(&self, _: &UdpSocket) -> Result<()> {
            Ok(())
        }
    }

    pub(super) fn wait_readable(socket: &UdpSocket, _: &Waker, wait: Duration) -> Result<()> {
        socket.set_read_timeout(Some(wait.max(SHORTEST_TIMEOUT)))
    }
}
