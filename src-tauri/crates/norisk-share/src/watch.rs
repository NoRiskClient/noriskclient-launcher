use std::io::ErrorKind;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use url::Url;

use str0m::change::SdpAnswer;
use str0m::media::{Direction, KeyframeRequestKind, MediaData, MediaKind, Mid};
use str0m::net::{Protocol, Receive};
use str0m::{Candidate, Event, IceConnectionState, Input, Output, Rtc};

use crate::decode::Decoder;
use crate::frame::LatestFrame;

const MAX_DATAGRAM: usize = 2000;
const IDLE_WAKE: Duration = Duration::from_millis(100);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);
const SIGNAL_TIMEOUT: Duration = Duration::from_secs(10);
const LEAVE_TIMEOUT: Duration = Duration::from_secs(3);
const KEYFRAME_THROTTLE: Duration = Duration::from_millis(500);

pub struct Watch {
    stop: Arc<AtomicBool>,
    frames: Arc<LatestFrame>,
    thread: Option<JoinHandle<()>>,
}

impl Watch {
    pub fn start(http_base: &str, room: &str, token: &str, decoder: Box<dyn Decoder>) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let frames = Arc::new(LatestFrame::default());
        let room_url = format!("{}/share/{room}", http_base.trim_end_matches('/'));
        let signal = Signal {
            offer_url: format!("{room_url}/offer?role=watch"),
            leave_url: format!("{room_url}/leave?role=watch"),
            authorization: format!("Bearer {token}"),
        };
        let http_base = http_base.to_owned();
        let mut session = Session { frames: frames.clone(), decoder, stop: stop.clone(), mid: None, last_keyframe_request: None };
        let thread = std::thread::Builder::new()
            .name("nrc-share-watch".into())
            .spawn(move || {
                match server_addr(&http_base).and_then(|server| session.run(server, &signal)) {
                    Ok(()) => log::info!("screen share ended"),
                    Err(e) => log::warn!("screen share failed: {e}"),
                }
                if session.stop.load(Ordering::Relaxed) {
                    leave(signal);
                }
            })
            .ok();
        Self { stop, frames, thread }
    }

    pub fn frames(&self) -> &Arc<LatestFrame> {
        &self.frames
    }

    pub fn is_running(&self) -> bool {
        self.thread.as_ref().is_some_and(|t| !t.is_finished())
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

struct Signal {
    offer_url: String,
    leave_url: String,
    authorization: String,
}

struct Session {
    frames: Arc<LatestFrame>,
    decoder: Box<dyn Decoder>,
    stop: Arc<AtomicBool>,
    mid: Option<Mid>,
    last_keyframe_request: Option<Instant>,
}

impl Session {
    fn run(&mut self, server: IpAddr, signal: &Signal) -> Result<(), String> {
        let socket = UdpSocket::bind((unspecified(server), 0)).map_err(|e| e.to_string())?;
        let local = SocketAddr::new(local_ip(server)?, socket.local_addr().map_err(|e| e.to_string())?.port());
        let mut rtc = new_rtc();
        rtc.add_local_candidate(Candidate::host(local, "udp").map_err(|e| e.to_string())?);
        let mut api = rtc.sdp_api();
        self.mid = Some(api.add_media(MediaKind::Video, Direction::RecvOnly, None, None, None));
        let (offer, pending) = api.apply().ok_or("no offer")?;
        let answer: SdpAnswer = agent(SIGNAL_TIMEOUT)
            .post(&signal.offer_url)
            .set("Authorization", &signal.authorization)
            .send_json(&offer)
            .map_err(signal_error)?
            .into_json()
            .map_err(|e| e.to_string())?;
        if self.stop.load(Ordering::Relaxed) {
            return Ok(());
        }
        rtc.sdp_api().accept_answer(pending, answer).map_err(|e| e.to_string())?;
        self.pump(&mut rtc, &socket, local)
    }

    fn pump(&mut self, rtc: &mut Rtc, socket: &UdpSocket, local: SocketAddr) -> Result<(), String> {
        let mut buf = vec![0; MAX_DATAGRAM];
        while rtc.is_alive() && !self.stop.load(Ordering::Relaxed) {
            let deadline = self.drain(rtc, socket)?;
            if let Some(e) = self.decoder.failure() {
                return Err(e);
            }
            let wait = deadline.saturating_duration_since(Instant::now()).clamp(Duration::from_millis(1), IDLE_WAKE);
            socket.set_read_timeout(Some(wait)).map_err(|e| e.to_string())?;
            let input = match socket.recv_from(&mut buf) {
                Ok((n, source)) => Receive::new(Protocol::Udp, source, local, &buf[..n])
                    .map(|receive| Input::Receive(Instant::now(), receive))
                    .unwrap_or(Input::Timeout(Instant::now())),
                Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::ConnectionReset) => {
                    Input::Timeout(Instant::now())
                }
                Err(e) => return Err(e.to_string()),
            };
            rtc.handle_input(input).map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    fn drain(&mut self, rtc: &mut Rtc, socket: &UdpSocket) -> Result<Instant, String> {
        loop {
            match rtc.poll_output().map_err(|e| e.to_string())? {
                Output::Timeout(t) => return Ok(t),
                Output::Transmit(t) => {
                    let _ = socket.send_to(&t.contents, t.destination);
                }
                Output::Event(Event::IceConnectionStateChange(IceConnectionState::Disconnected)) => rtc.disconnect(),
                Output::Event(Event::MediaData(data)) => self.on_media(rtc, &data),
                Output::Event(_) => {}
            }
        }
    }

    fn on_media(&mut self, rtc: &mut Rtc, data: &MediaData) {
        let decoded = data.contiguous && self.decoder.decode(&data.data, &self.frames).is_ok();
        if !decoded {
            self.request_keyframe(rtc);
        }
    }

    fn request_keyframe(&mut self, rtc: &mut Rtc) {
        let now = Instant::now();
        if self.last_keyframe_request.is_some_and(|t| now - t < KEYFRAME_THROTTLE) {
            return;
        }
        if let Some(mut writer) = self.mid.and_then(|mid| rtc.writer(mid)) {
            if writer.request_keyframe(None, KeyframeRequestKind::Pli).is_ok() {
                self.last_keyframe_request = Some(now);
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

fn leave(signal: Signal) {
    let _ = std::thread::Builder::new().name("nrc-share-leave".into()).spawn(move || {
        if let Err(e) = agent(LEAVE_TIMEOUT).post(&signal.leave_url).set("Authorization", &signal.authorization).call() {
            log::debug!("screen share leave not sent: {}", signal_error(e));
        }
    });
}

fn new_rtc() -> Rtc {
    let mut config = Rtc::builder().clear_codecs();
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

    struct NoDecoder;

    impl Decoder for NoDecoder {
        fn decode(&mut self, _: &[u8], _: &LatestFrame) -> Result<bool, String> {
            Ok(false)
        }
    }

    #[test]
    fn starting_and_stopping_never_waits_for_the_network() {
        let started = Instant::now();
        let watch = Watch::start("http://10.255.255.1:8211", "room", "token", Box::new(NoDecoder));
        assert!(watch.is_running());
        drop(watch);
        assert!(started.elapsed() < Duration::from_millis(500), "took {:?}", started.elapsed());
    }
}

