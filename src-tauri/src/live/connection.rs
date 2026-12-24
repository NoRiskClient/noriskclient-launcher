use crate::error::{AppError, Result};
use crate::live::protocol::{app_event, parse_frame, should_refresh_token, typing_frame};
use futures_util::{SinkExt, StreamExt};
use log::{info, warn};
use norisk_voice::control::{parse_gateway_text, GatewayTransport};
use serde_json::Value;
use std::future::Future;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::{mpsc, Mutex};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::header::AUTHORIZATION;
use tokio_tungstenite::tungstenite::http::HeaderValue;
use tokio_tungstenite::tungstenite::Message;

const FIRST_RETRY: Duration = Duration::from_secs(1);
const LONGEST_RETRY: Duration = Duration::from_secs(60);
const STABLE_AFTER: Duration = Duration::from_secs(10);
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(15);
const LONGEST_SILENCE: Duration = Duration::from_secs(90);

pub struct LiveTarget {
    pub url: String,
    pub token: String,
}

pub trait LiveAccess: Send + Sync + 'static {
    fn target(&self, fresh_token: bool) -> impl Future<Output = Result<Option<LiveTarget>>> + Send;
}

pub trait LiveEvents: Send + Sync + 'static {
    fn emit(&self, event: &str, payload: Value);

    fn voice(&self, _body: Vec<u8>) {}

    fn connected(&self) {}

    fn signed_out(&self) {}
}

enum Command {
    Disconnect,
    RetryNow,
    Typing(String),
    Binary(Vec<u8>),
}

enum Ended {
    ByUs,
    NeedsFreshToken,
    Dropped,
}

struct Session {
    url: String,
    commands: mpsc::Sender<Command>,
    connected: Arc<AtomicBool>,
}

struct Current<E> {
    events: E,
    generation: Arc<AtomicU64>,
    mine: u64,
}

impl<E: LiveEvents> Current<E> {
    fn emit(&self, event: &str, payload: Value) {
        if self.generation.load(Ordering::SeqCst) == self.mine {
            self.events.emit(event, payload);
        }
    }

    fn voice(&self, body: Vec<u8>) {
        if self.generation.load(Ordering::SeqCst) == self.mine {
            self.events.voice(body);
        }
    }

    fn connected(&self) {
        if self.generation.load(Ordering::SeqCst) == self.mine {
            self.events.connected();
        }
    }
}

#[derive(Default)]
pub struct LiveConnection {
    generation: Arc<AtomicU64>,
    session: Mutex<Option<Session>>,
    binary: std::sync::Mutex<Option<mpsc::Sender<Command>>>,
}

impl GatewayTransport for LiveConnection {
    fn send_binary(&self, frame: Vec<u8>) -> bool {
        let sender = self.binary.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        sender.as_ref().is_some_and(|sender| sender.try_send(Command::Binary(frame)).is_ok())
    }
}

impl LiveConnection {
    pub async fn is_connected(&self) -> bool {
        self.session.lock().await.as_ref().is_some_and(|session| session.connected.load(Ordering::Relaxed))
    }

    pub async fn connect(&self, events: impl LiveEvents, access: Arc<impl LiveAccess>) -> Result<bool> {
        let mut session = self.session.lock().await;
        let target = access.target(false).await?;
        if let (Some(running), Some(target)) = (session.as_ref(), target.as_ref()) {
            if running.url == target.url && !running.commands.is_closed() {
                if !running.connected.load(Ordering::Relaxed) {
                    let _ = running.commands.try_send(Command::RetryNow);
                }
                return Ok(true);
            }
        }
        if let Some(old) = session.take() {
            self.set_binary(None);
            self.generation.fetch_add(1, Ordering::SeqCst);
            let _ = old.commands.send(Command::Disconnect).await;
            events.emit("live:disconnected", Value::Null);
        }
        let Some(target) = target else {
            events.signed_out();
            return Ok(false);
        };
        let (commands, receiver) = mpsc::channel(32);
        let connected = Arc::new(AtomicBool::new(false));
        let current = Current { events, generation: self.generation.clone(), mine: self.generation.load(Ordering::SeqCst) };
        self.set_binary(Some(commands.clone()));
        *session = Some(Session { url: target.url.clone(), commands, connected: connected.clone() });
        tokio::spawn(run(current, access, target, connected, receiver));
        Ok(true)
    }

    pub async fn reconnect(&self, events: impl LiveEvents, access: Arc<impl LiveAccess>) -> Result<bool> {
        self.disconnect().await;
        events.emit("live:disconnected", Value::Null);
        self.connect(events, access).await
    }

    pub async fn disconnect(&self) {
        if let Some(old) = self.session.lock().await.take() {
            self.set_binary(None);
            self.generation.fetch_add(1, Ordering::SeqCst);
            let _ = old.commands.send(Command::Disconnect).await;
        }
    }

    fn set_binary(&self, sender: Option<mpsc::Sender<Command>>) {
        *self.binary.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = sender;
    }

    pub async fn send_typing(&self, chat_id: String) -> Result<()> {
        if let Some(session) = self.session.lock().await.as_ref() {
            session
                .commands
                .send(Command::Typing(chat_id))
                .await
                .map_err(|e| AppError::Other(format!("Live connection is gone: {e}")))?;
        }
        Ok(())
    }
}

async fn run<E: LiveEvents>(
    events: Current<E>,
    access: Arc<impl LiveAccess>,
    first: LiveTarget,
    connected: Arc<AtomicBool>,
    mut commands: mpsc::Receiver<Command>,
) {
    let mut target = Some(first);
    let mut fresh_token = false;
    let mut retry = FIRST_RETRY;
    loop {
        let started = Instant::now();
        let current = match target.take() {
            Some(current) => Ok(Some(current)),
            None => access.target(fresh_token).await,
        };
        let ended = match current {
            Ok(Some(current)) => connect_once(&events, &current, &connected, &mut commands).await,
            Ok(None) => return,
            Err(e) => Err(e),
        };
        fresh_token = false;
        match ended {
            Ok(Ended::ByUs) => return,
            Ok(Ended::NeedsFreshToken) => {
                fresh_token = true;
                retry = FIRST_RETRY;
                continue;
            }
            Ok(Ended::Dropped) if started.elapsed() >= STABLE_AFTER => retry = FIRST_RETRY,
            Ok(Ended::Dropped) => {}
            Err(e) => warn!("[Live] Connection failed: {e}"),
        }
        tokio::select! {
            _ = tokio::time::sleep(retry) => {}
            command = commands.recv() => if matches!(command, Some(Command::Disconnect) | None) { return },
        }
        retry = (retry * 2).min(LONGEST_RETRY);
    }
}

async fn connect_once<E: LiveEvents>(
    events: &Current<E>,
    target: &LiveTarget,
    connected: &AtomicBool,
    commands: &mut mpsc::Receiver<Command>,
) -> Result<Ended> {
    let mut request = target
        .url
        .as_str()
        .into_client_request()
        .map_err(|e| AppError::Other(format!("Invalid live address: {e}")))?;
    let bearer = HeaderValue::from_str(&format!("Bearer {}", target.token))
        .map_err(|e| AppError::Other(format!("Invalid token header: {e}")))?;
    request.headers_mut().insert(AUTHORIZATION, bearer);

    let (stream, _) = tokio::time::timeout(HANDSHAKE_TIMEOUT, tokio_tungstenite::connect_async(request))
        .await
        .map_err(|_| AppError::Other("Live handshake timed out".to_string()))?
        .map_err(|e| AppError::Other(format!("Live handshake failed: {e}")))?;
    info!("[Live] Connected");
    connected.store(true, Ordering::Relaxed);
    events.emit("live:connected", Value::Null);
    events.connected();
    let (mut write, mut read) = stream.split();
    let mut last_heard = tokio::time::Instant::now();

    let ended = loop {
        tokio::select! {
            message = tokio::time::timeout_at(last_heard + LONGEST_SILENCE, read.next()) => match heard(message, &mut last_heard) {
                Some(Ok(Message::Text(text))) => {
                    if let Some(body) = parse_gateway_text(&text) {
                        events.voice(body);
                    } else if let Some((event, payload)) = parse_frame(&text).and_then(|(channel, payload)| app_event(channel, payload)) {
                        events.emit(event, payload);
                    }
                }
                Some(Ok(Message::Ping(data))) => {
                    if write.send(Message::Pong(data)).await.is_err() {
                        break Ended::Dropped;
                    }
                }
                Some(Ok(Message::Close(frame))) => {
                    let refresh = frame.as_ref().is_some_and(|f| should_refresh_token(f.code.into(), &f.reason));
                    break if refresh { Ended::NeedsFreshToken } else { Ended::Dropped };
                }
                Some(Err(_)) | None => break Ended::Dropped,
                Some(Ok(_)) => {}
            },
            command = commands.recv() => match command {
                Some(Command::RetryNow) => {}
                Some(Command::Typing(chat_id)) => {
                    let _ = write.send(Message::Text(typing_frame(&chat_id))).await;
                }
                Some(Command::Binary(frame)) => {
                    if write.send(Message::Binary(frame)).await.is_err() {
                        break Ended::Dropped;
                    }
                }
                Some(Command::Disconnect) | None => {
                    let _ = write.close().await;
                    break Ended::ByUs;
                }
            },
        }
    };

    connected.store(false, Ordering::Relaxed);
    events.emit("live:disconnected", Value::Null);
    Ok(ended)
}

fn heard<T>(message: std::result::Result<Option<T>, tokio::time::error::Elapsed>, last_heard: &mut tokio::time::Instant) -> Option<T> {
    *last_heard = tokio::time::Instant::now();
    message.ok().flatten()
}
