use std::io::ErrorKind;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, ToSocketAddrs, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use str0m::change::SdpAnswer;
use str0m::media::{Direction, KeyframeRequestKind, MediaData, MediaKind, Mid};
use str0m::net::{Protocol, Receive};
use str0m::{Candidate, Event, IceConnectionState, Input, Output, Rtc};

use crate::decode::Decoder;
use crate::frame::LatestFrame;

const MAX_DATAGRAM: usize = 2000;
const IDLE_WAKE: Duration = Duration::from_millis(100);
const SIGNAL_TIMEOUT: Duration = Duration::from_secs(10);
const LEAVE_TIMEOUT: Duration = Duration::from_secs(3);

pub struct Watch {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Watch {
    pub fn start(http_base: &str, room: &str, token: &str, frames: Arc<LatestFrame>, decoder: Box<dyn Decoder>) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let room_url = format!("{}/share/{room}", http_base.trim_end_matches('/'));
        let offer_url = format!("{room_url}/offer?role=watch");
        let leave_url = format!("{room_url}/leave?role=watch");
        let authorization = format!("Bearer {token}");
        let server = server_ip(http_base);
        let running = stop.clone();
        let thread = std::thread::Builder::new()
            .name("nrc-share-watch".into())
            .spawn(move || {
                let mut session = Session { frames, decoder, stop: running, mid: None };
                match server.and_then(|server| session.run(server, &offer_url, &authorization)) {
                    Ok(()) => log::warn!("screen share ended"),
                    Err(e) => log::warn!("screen share failed: {e}"),
                }
                session.frames.clear();
                if session.stop.load(Ordering::Relaxed) {
                    leave(leave_url, authorization);
                }
            })
            .ok();
        Self { stop, thread }
    }

    pub fn is_running(&self) -> bool {
        self.thread.as_ref().is_some_and(|t| !t.is_finished())
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

struct Session {
    frames: Arc<LatestFrame>,
    decoder: Box<dyn Decoder>,
    stop: Arc<AtomicBool>,
    mid: Option<Mid>,
}

impl Session {
    fn run(&mut self, server: IpAddr, offer_url: &str, authorization: &str) -> Result<(), String> {
        let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).map_err(|e| e.to_string())?;
        let local = SocketAddr::new(local_ip(server)?, socket.local_addr().map_err(|e| e.to_string())?.port());
        let mut rtc = new_rtc();
        rtc.add_local_candidate(Candidate::host(local, "udp").map_err(|e| e.to_string())?);
        let mut api = rtc.sdp_api();
        self.mid = Some(api.add_media(MediaKind::Video, Direction::RecvOnly, None, None, None));
        let (offer, pending) = api.apply().ok_or("no offer")?;
        let answer: SdpAnswer = ureq::post(offer_url)
            .timeout(SIGNAL_TIMEOUT)
            .set("Authorization", authorization)
            .send_json(&offer)
            .map_err(|e| e.to_string())?
            .into_json()
            .map_err(|e| e.to_string())?;
        rtc.sdp_api().accept_answer(pending, answer).map_err(|e| e.to_string())?;
        self.pump(&mut rtc, &socket, local)
    }

    fn pump(&mut self, rtc: &mut Rtc, socket: &UdpSocket, local: SocketAddr) -> Result<(), String> {
        let mut buf = vec![0; MAX_DATAGRAM];
        while rtc.is_alive() && !self.stop.load(Ordering::Relaxed) {
            let deadline = self.drain(rtc, socket)?;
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
            if let Some(mut writer) = self.mid.and_then(|mid| rtc.writer(mid)) {
                let _ = writer.request_keyframe(None, KeyframeRequestKind::Pli);
            }
        }
    }
}

fn leave(url: String, authorization: String) {
    let _ = std::thread::Builder::new().name("nrc-share-leave".into()).spawn(move || {
        if let Err(e) = ureq::post(&url).timeout(LEAVE_TIMEOUT).set("Authorization", &authorization).call() {
            log::debug!("screen share leave not sent: {e}");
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

fn server_ip(http_base: &str) -> Result<IpAddr, String> {
    let authority = http_base.split("://").last().unwrap_or(http_base).split('/').next().unwrap_or_default();
    let host_port = if authority.contains(':') { authority.to_string() } else { format!("{authority}:80") };
    host_port
        .to_socket_addrs()
        .map_err(|e| e.to_string())?
        .next()
        .map(|addr| addr.ip())
        .ok_or_else(|| format!("no address for {authority}"))
}

fn local_ip(server: IpAddr) -> Result<IpAddr, String> {
    let probe = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).map_err(|e| e.to_string())?;
    probe.connect((server, 9)).map_err(|e| e.to_string())?;
    probe.local_addr().map(|addr| addr.ip()).map_err(|e| e.to_string())
}
