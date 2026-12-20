use std::io::Read;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use str0m::change::SdpAnswer;
use str0m::channel::ChannelId;
use str0m::media::{Direction, MediaKind, Mid, Simulcast};
use str0m::net::{Protocol, Receive};
use str0m::{Candidate, Event, IceConnectionState, Input, Output, Rtc};
use url::{Host, Url};

use crate::receive::{Receiver, Waker};

const CHANNEL: &str = "layers";
const MAX_DATAGRAM: usize = 2000;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);
const SIGNAL_TIMEOUT: Duration = Duration::from_secs(10);
const LEAVE_TIMEOUT: Duration = Duration::from_secs(3);
const STATS_INTERVAL: Duration = Duration::from_secs(1);
const MAX_ANSWER_BYTES: u64 = 256 * 1024;
const REORDER_PACKETS: usize = 1000;
const SOCKET_BUFFER: usize = 4 << 20;

pub struct Signal {
    server: Url,
    pub offer_url: String,
    pub leave_url: String,
    pub authorization: String,
}

impl Signal {
    pub fn new(http_base: &str, room: &str, role: &str, token: &str) -> Result<Self, String> {
        let server = server_url(http_base)?;
        let room_url = format!("{}/share/{room}", server.as_str().trim_end_matches('/'));
        Ok(Self {
            server,
            offer_url: format!("{room_url}/offer?role={role}"),
            leave_url: format!("{room_url}/leave?role={role}"),
            authorization: format!("Bearer {token}"),
        })
    }

    pub fn server_addr(&self) -> Result<IpAddr, String> {
        let addresses = self.server.socket_addrs(|| None).map_err(|e| e.to_string())?;
        addresses.first().map(|address| address.ip()).ok_or_else(|| "share server has no address".to_owned())
    }

    pub(crate) fn offer(&self, offer: serde_json::Value) -> Result<serde_json::Value, String> {
        let answer = agent(SIGNAL_TIMEOUT).post(&self.offer_url).set("Authorization", &self.authorization).send_json(offer).map_err(signal_error)?;
        serde_json::from_reader(answer.into_reader().take(MAX_ANSWER_BYTES)).map_err(|e| e.to_string())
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
    receiver: Receiver,
    local: SocketAddr,
}

impl Connection {
    pub(crate) fn open(signal: &Signal, direction: Direction, simulcast: Option<Simulcast>, waker: Waker, stop: &AtomicBool) -> Result<Option<Self>, String> {
        let server = signal.server_addr()?;
        let socket = bind(unspecified(server)).map_err(|e| e.to_string())?;
        let local = SocketAddr::new(local_ip(server)?, socket.local_addr().map_err(|e| e.to_string())?.port());
        let mut rtc = new_rtc();
        rtc.add_local_candidate(Candidate::host(local, "udp").map_err(|e| e.to_string())?);
        let mut api = rtc.sdp_api();
        let mid = api.add_media(MediaKind::Video, direction, None, None, simulcast);
        let channel = api.add_channel(CHANNEL.into());
        let (offer, pending) = api.apply().ok_or("no offer")?;
        let answer = signal.offer(serde_json::to_value(&offer).map_err(|e| e.to_string())?)?;
        let answer: SdpAnswer = serde_json::from_value(answer).map_err(|e| e.to_string())?;
        if stop.load(Ordering::Relaxed) {
            return Ok(None);
        }
        rtc.sdp_api().accept_answer(pending, answer).map_err(|e| e.to_string())?;
        let receiver = Receiver::new(socket, waker).map_err(|e| e.to_string())?;
        Ok(Some(Self { rtc, mid, channel, receiver, local }))
    }

    pub(crate) fn pump(&mut self, stop: &AtomicBool, peer: &mut impl Peer) -> Result<(), String> {
        let mut buf = vec![0; MAX_DATAGRAM];
        while self.rtc.is_alive() && !stop.load(Ordering::Relaxed) {
            self.drain(peer)?;
            peer.tick(&mut self.rtc)?;
            let deadline = self.drain(peer)?;
            let wait = deadline.saturating_duration_since(Instant::now()).min(peer.idle_wake());
            let input = match self.receiver.receive(&mut buf, wait).map_err(|e| e.to_string())? {
                Some((n, source)) => Receive::new(Protocol::Udp, source, self.local, &buf[..n])
                    .map(|receive| Input::Receive(Instant::now(), receive))
                    .unwrap_or(Input::Timeout(Instant::now())),
                None => Input::Timeout(Instant::now()),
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
                    let _ = self.receiver.socket().send_to(&t.contents, t.destination);
                }
                Output::Event(Event::IceConnectionStateChange(IceConnectionState::Disconnected)) => self.rtc.disconnect(),
                Output::Event(event) => peer.on_event(&mut self.rtc, event),
            }
        }
    }
}

fn agent(timeout: Duration) -> ureq::Agent {
    ureq::AgentBuilder::new().timeout_connect(CONNECT_TIMEOUT).timeout(timeout).redirects(0).build()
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

fn server_url(http_base: &str) -> Result<Url, String> {
    let url = Url::parse(http_base).map_err(|e| e.to_string())?;
    let is_encrypted = url.scheme() == "https";
    if !is_encrypted && !(url.scheme() == "http" && is_this_computer(&url)) {
        return Err("the share server does not use https".into());
    }
    let has_extras = !url.username().is_empty() || url.password().is_some() || url.query().is_some() || url.fragment().is_some();
    if has_extras {
        return Err("the share server address has more than a host and a path".into());
    }
    Ok(url)
}

fn is_this_computer(url: &Url) -> bool {
    match url.host() {
        Some(Host::Ipv4(ip)) => ip.is_loopback(),
        Some(Host::Ipv6(ip)) => ip.is_loopback(),
        Some(Host::Domain(name)) => name == "localhost",
        None => false,
    }
}

pub fn unspecified(server: IpAddr) -> IpAddr {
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
