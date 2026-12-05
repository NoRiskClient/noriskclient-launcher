use std::io;
use std::net::SocketAddr;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use tokio::net::UdpSocket;
use tokio::sync::mpsc;
use tokio::time::{interval, Instant, MissedTickBehavior};
use uuid::Uuid;

use crate::wire::crypto::{Cipher, Secret};
use crate::wire::udp::{self, ClientPacket, ServerPacket, MAX_SEALED};

const EVENT_QUEUE: usize = 256;
const COMMAND_QUEUE: usize = 64;

#[derive(Debug, Clone)]
pub struct SessionConfig {
    pub server: String,
    pub player: Uuid,
    pub secret: Secret,
    pub keep_alive: Duration,
    pub missed_keep_alives: u32,
    pub retry_interval: Duration,
}

impl SessionConfig {
    pub fn new(server: String, player: Uuid, secret: Secret) -> Self {
        Self { server, player, secret, keep_alive: Duration::from_secs(1), missed_keep_alives: 10, retry_interval: Duration::from_secs(1) }
    }

    fn timeout(&self) -> Duration {
        self.keep_alive * self.missed_keep_alives.max(1)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct IncomingAudio {
    pub sender: Uuid,
    pub seq: i64,
    pub data: Vec<u8>,
    pub distance: Option<f32>,
    pub whispering: bool,
    pub group: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum SessionEvent {
    Connected,
    Reconnecting,
    Audio(IncomingAudio),
}

enum Command {
    Mic(Vec<u8>, bool),
    Ping,
    PlayerList(Vec<Uuid>),
    Reconnect,
    Close,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Authenticating,
    Checking,
    Connected,
}

pub struct Session {
    commands: mpsc::Sender<Command>,
}

impl Session {
    pub async fn start(config: SessionConfig) -> io::Result<(Self, mpsc::Receiver<SessionEvent>)> {
        let server = resolve(&config.server).await?;
        let socket = bind(server).await?;
        let (commands, command_rx) = mpsc::channel(COMMAND_QUEUE);
        let (events, event_rx) = mpsc::channel(EVENT_QUEUE);
        let cipher = Cipher::new(&config.secret);
        let worker = Worker { config, cipher, server, socket, events, state: State::Authenticating, seq: 0, last_seen: Instant::now() };
        tokio::spawn(worker.run(command_rx));
        Ok((Self { commands }, event_rx))
    }

    pub fn send_mic(&self, opus: Vec<u8>, whispering: bool) {
        self.command(Command::Mic(opus, whispering));
    }

    pub fn ping(&self) {
        self.command(Command::Ping);
    }

    pub fn send_player_list(&self, players: Vec<Uuid>) {
        self.command(Command::PlayerList(players));
    }

    pub fn reconnect(&self) {
        self.command(Command::Reconnect);
    }

    pub fn close(&self) {
        self.command(Command::Close);
    }

    fn command(&self, command: Command) {
        if self.commands.try_send(command).is_err() {
            log::debug!("[Voice] Session command dropped");
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.close();
    }
}

async fn resolve(server: &str) -> io::Result<SocketAddr> {
    tokio::net::lookup_host(server)
        .await?
        .next()
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "voice host did not resolve"))
}

async fn bind(server: SocketAddr) -> io::Result<UdpSocket> {
    let local: SocketAddr = if server.is_ipv4() { ([0, 0, 0, 0], 0).into() } else { ([0u16; 8], 0).into() };
    let socket = UdpSocket::bind(local).await?;
    socket.connect(server).await?;
    Ok(socket)
}

fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

struct Worker {
    config: SessionConfig,
    cipher: Cipher,
    server: SocketAddr,
    socket: UdpSocket,
    events: mpsc::Sender<SessionEvent>,
    state: State,
    seq: i64,
    last_seen: Instant,
}

impl Worker {
    async fn run(mut self, mut commands: mpsc::Receiver<Command>) {
        let mut retry = interval(self.config.retry_interval);
        retry.set_missed_tick_behavior(MissedTickBehavior::Delay);
        let mut watchdog = interval(self.config.keep_alive);
        watchdog.set_missed_tick_behavior(MissedTickBehavior::Delay);
        let mut buf = vec![0u8; MAX_SEALED + 64];
        loop {
            tokio::select! {
                received = self.socket.recv(&mut buf) => match received {
                    Ok(n) => {
                        if !self.on_datagram(&mut buf[..n]).await {
                            return;
                        }
                    }
                    Err(e) => log::debug!("[Voice] UDP receive failed: {e}"),
                },
                _ = retry.tick() => self.retry().await,
                _ = watchdog.tick() => {
                    if self.state == State::Connected && self.last_seen.elapsed() >= self.config.timeout() {
                        log::info!("[Voice] Voice server stopped answering, reconnecting");
                        if !self.reconnect().await {
                            return;
                        }
                    }
                }
                command = commands.recv() => match command {
                    Some(Command::Close) | None => return,
                    Some(Command::Reconnect) => {
                        if !self.reconnect().await {
                            return;
                        }
                    }
                    Some(command) => self.on_command(command).await,
                },
            }
        }
    }

    async fn send(&self, packet: &ClientPacket<'_>) {
        let datagram = udp::encode_client(&self.cipher, self.config.player, packet);
        if let Err(e) = self.socket.send(&datagram).await {
            log::debug!("[Voice] UDP send failed: {e}");
        }
    }

    async fn retry(&self) {
        match self.state {
            State::Authenticating => self.send(&ClientPacket::Authenticate { player: self.config.player, secret: self.config.secret }).await,
            State::Checking => self.send(&ClientPacket::ConnectionCheck).await,
            State::Connected => {}
        }
    }

    async fn reconnect(&mut self) -> bool {
        if self.events.send(SessionEvent::Reconnecting).await.is_err() {
            return false;
        }
        let server = resolve(&self.config.server).await.unwrap_or(self.server);
        match bind(server).await {
            Ok(socket) => {
                self.socket = socket;
                self.server = server;
            }
            Err(e) => log::warn!("[Voice] Could not open a new UDP socket: {e}"),
        }
        self.state = State::Authenticating;
        self.retry().await;
        true
    }

    async fn on_command(&mut self, command: Command) {
        match command {
            Command::Mic(data, whispering) => {
                if self.state != State::Connected {
                    return;
                }
                let seq = self.seq;
                self.seq += 1;
                self.send(&ClientPacket::Mic { data: &data, seq, whispering }).await;
            }
            Command::Ping => self.send(&ClientPacket::Ping { id: Uuid::new_v4(), timestamp: now_ms() }).await,
            Command::PlayerList(players) => self.send(&ClientPacket::PlayerList(&players)).await,
            Command::Reconnect | Command::Close => {}
        }
    }

    async fn on_datagram(&mut self, datagram: &mut [u8]) -> bool {
        let packet = match udp::decode_server(&self.cipher, datagram) {
            Ok(Some(packet)) => packet,
            Ok(None) => return true,
            Err(e) => {
                log::debug!("[Voice] Dropped datagram: {e}");
                return true;
            }
        };
        self.last_seen = Instant::now();
        let event = match packet {
            ServerPacket::AuthenticateAck => {
                if self.state == State::Authenticating {
                    self.state = State::Checking;
                    self.send(&ClientPacket::ConnectionCheck).await;
                }
                None
            }
            ServerPacket::ConnectionCheckAck => {
                let newly = self.state == State::Checking;
                if newly {
                    self.state = State::Connected;
                    log::info!("[Voice] Connected to voice server");
                }
                newly.then_some(SessionEvent::Connected)
            }
            ServerPacket::KeepAlive => {
                self.send(&ClientPacket::KeepAlive).await;
                None
            }
            ServerPacket::Ping { id, timestamp } => {
                self.send(&ClientPacket::Ping { id, timestamp }).await;
                None
            }
            ServerPacket::PlayerSound { sender, data, seq, distance, whispering } => {
                Some(SessionEvent::Audio(IncomingAudio { sender, seq, data, distance: Some(distance), whispering, group: false }))
            }
            ServerPacket::GroupSound { sender, data, seq } => {
                Some(SessionEvent::Audio(IncomingAudio { sender, seq, data, distance: None, whispering: false, group: true }))
            }
        };
        match event {
            Some(SessionEvent::Audio(audio)) => {
                !matches!(self.events.try_send(SessionEvent::Audio(audio)), Err(mpsc::error::TrySendError::Closed(_)))
            }
            Some(event) => self.events.send(event).await.is_ok(),
            None => true,
        }
    }
}
