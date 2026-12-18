use std::io::ErrorKind;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use str0m::change::SdpAnswer;
use str0m::channel::ChannelId;
use str0m::media::{Direction, MediaKind, Mid, Simulcast};
use str0m::net::{Protocol, Receive};
use str0m::{Candidate, Event, IceConnectionState, Input, Output, Rtc};
use url::Url;

const CHANNEL: &str = "layers";
const MAX_DATAGRAM: usize = 2000;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);
const SIGNAL_TIMEOUT: Duration = Duration::from_secs(10);
const LEAVE_TIMEOUT: Duration = Duration::from_secs(3);
const STATS_INTERVAL: Duration = Duration::from_secs(1);
const REORDER_PACKETS: usize = 1000;
const SOCKET_BUFFER: usize = 4 << 20;

pub(crate) struct Signal {
    offer_url: String,
    leave_url: String,
    authorization: String,
}

impl Signal {
    pub(crate) fn new(http_base: &str, room: &str, role: &str, token: &str) -> Self {
        let room_url = format!("{}/share/{room}", http_base.trim_end_matches('/'));
        Self {
            offer_url: format!("{room_url}/offer?role={role}"),
            leave_url: format!("{room_url}/leave?role={role}"),
            authorization: format!("Bearer {token}"),
        }
    }

    pub(crate) fn leave(self) {
        let _ = std::thread::Builder::new().name("nrc-share-leave".into()).spawn(move || {
            if let Err(e) = agent(LEAVE_TIMEOUT).post(&self.leave_url).set("Authorization", &self.authorization).call() {
                log::debug!("screen share leave not sent: {}", signal_error(e));
            }
        });
    }
}

pub(crate) trait Peer {
    fn on_event(&mut self, rtc: &mut Rtc, event: Event);

    fn tick(&mut self, rtc: &mut Rtc) -> Result<(), String>;

    fn idle_wake(&self) -> Duration;
}

pub(crate) struct Connection {
    pub rtc: Rtc,
    pub mid: Mid,
    pub channel: ChannelId,
    socket: UdpSocket,
    local: SocketAddr,
}

impl Connection {
    pub(crate) fn open(http_base: &str, signal: &Signal, direction: Direction, simulcast: Option<Simulcast>, stop: &AtomicBool) -> Result<Option<Self>, String> {
        let server = server_addr(http_base)?;
        let socket = bind(unspecified(server)).map_err(|e| e.to_string())?;
        let local = SocketAddr::new(local_ip(server)?, socket.local_addr().map_err(|e| e.to_string())?.port());
        let mut rtc = new_rtc();
        rtc.add_local_candidate(Candidate::host(local, "udp").map_err(|e| e.to_string())?);
        let mut api = rtc.sdp_api();
        let mid = api.add_media(MediaKind::Video, direction, None, None, simulcast);
        let channel = api.add_channel(CHANNEL.into());
        let (offer, pending) = api.apply().ok_or("no offer")?;
        let answer: SdpAnswer = agent(SIGNAL_TIMEOUT)
            .post(&signal.offer_url)
            .set("Authorization", &signal.authorization)
            .send_json(&offer)
            .map_err(signal_error)?
            .into_json()
            .map_err(|e| e.to_string())?;
        if stop.load(Ordering::Relaxed) {
            return Ok(None);
        }
        rtc.sdp_api().accept_answer(pending, answer).map_err(|e| e.to_string())?;
        Ok(Some(Self { rtc, mid, channel, socket, local }))
    }

    pub(crate) fn pump(&mut self, stop: &AtomicBool, peer: &mut impl Peer) -> Result<(), String> {
        let mut buf = vec![0; MAX_DATAGRAM];
        while self.rtc.is_alive() && !stop.load(Ordering::Relaxed) {
            let deadline = self.drain(peer)?;
            peer.tick(&mut self.rtc)?;
            let wait = deadline.saturating_duration_since(Instant::now()).clamp(Duration::from_millis(1), peer.idle_wake());
            self.socket.set_read_timeout(Some(wait)).map_err(|e| e.to_string())?;
            let input = match self.socket.recv_from(&mut buf) {
                Ok((n, source)) => Receive::new(Protocol::Udp, source, self.local, &buf[..n])
                    .map(|receive| Input::Receive(Instant::now(), receive))
                    .unwrap_or(Input::Timeout(Instant::now())),
                Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::ConnectionReset) => Input::Timeout(Instant::now()),
                Err(e) => return Err(e.to_string()),
            };
            self.rtc.handle_input(input).map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    fn drain(&mut self, peer: &mut impl Peer) -> Result<Instant, String> {
        loop {
            match self.rtc.poll_output().map_err(|e| e.to_string())? {
                Output::Timeout(t) => return Ok(t),
                Output::Transmit(t) => {
                    let _ = self.socket.send_to(&t.contents, t.destination);
                }
                Output::Event(Event::IceConnectionStateChange(IceConnectionState::Disconnected)) => self.rtc.disconnect(),
                Output::Event(event) => peer.on_event(&mut self.rtc, event),
            }
        }
    }
}

fn agent(timeout: Duration) -> ureq::Agent {
    ureq::AgentBuilder::new().timeout_connect(CONNECT_TIMEOUT).timeout(timeout).build()
}

fn signal_error(e: ureq::Error) -> String {
    match e {
        ureq::Error::Status(code, _) => format!("share server answered {code}"),
        ureq::Error::Transport(t) => format!("share server unreachable: {}", t.kind()),
    }
}

fn new_rtc() -> Rtc {
    let mut config = Rtc::builder().clear_codecs().set_stats_interval(Some(STATS_INTERVAL)).set_reordering_size_video(REORDER_PACKETS);
    let codecs = config.codec_config();
    codecs.add_h264(108.into(), Some(109.into()), true, 0x42e01f);
    codecs.add_h264(127.into(), Some(121.into()), true, 0x42001f);
    config.build(Instant::now())
}

fn server_addr(http_base: &str) -> Result<IpAddr, String> {
    let url = Url::parse(http_base).map_err(|e| e.to_string())?;
    url.socket_addrs(|| None)
        .map_err(|e| e.to_string())?
        .first()
        .map(|addr| addr.ip())
        .ok_or_else(|| "share server has no address".to_owned())
}

fn unspecified(server: IpAddr) -> IpAddr {
    match server {
        IpAddr::V4(_) => Ipv4Addr::UNSPECIFIED.into(),
        IpAddr::V6(_) => Ipv6Addr::UNSPECIFIED.into(),
    }
}

fn bind(ip: IpAddr) -> std::io::Result<UdpSocket> {
    let address = SocketAddr::new(ip, 0);
    let socket = socket2::Socket::new(socket2::Domain::for_address(address), socket2::Type::DGRAM, Some(socket2::Protocol::UDP))?;
    let _ = socket.set_recv_buffer_size(SOCKET_BUFFER);
    let _ = socket.set_send_buffer_size(SOCKET_BUFFER);
    socket.bind(&address.into())?;
    Ok(socket.into())
}

fn local_ip(server: IpAddr) -> Result<IpAddr, String> {
    let probe = UdpSocket::bind((unspecified(server), 0)).map_err(|e| e.to_string())?;
    probe.connect((server, 9)).map_err(|e| e.to_string())?;
    probe.local_addr().map(|addr| addr.ip()).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn share_hosts_may_be_ipv4_or_ipv6_literals() {
        assert_eq!(server_addr("http://127.0.0.1:8211"), Ok(Ipv4Addr::LOCALHOST.into()));
        assert_eq!(server_addr("http://[::1]:8211/"), Ok(Ipv6Addr::LOCALHOST.into()));
        assert_eq!(server_addr("https://[::1]"), Ok(Ipv6Addr::LOCALHOST.into()));
        assert!(server_addr("not a url").is_err());
        assert_eq!(unspecified(Ipv6Addr::LOCALHOST.into()), IpAddr::from(Ipv6Addr::UNSPECIFIED));
    }

    #[test]
    fn signal_urls_carry_the_role() {
        let signal = Signal::new("http://host:8211/", "room", "share", "t");
        assert_eq!(signal.offer_url, "http://host:8211/share/room/offer?role=share");
        assert_eq!(signal.leave_url, "http://host:8211/share/room/leave?role=share");
        assert_eq!(signal.authorization, "Bearer t");
    }
}
