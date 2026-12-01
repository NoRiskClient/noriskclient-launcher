use crate::error::{AppError, Result};
use crate::live::protocol::{app_event, parse_frame, should_refresh_token, typing_frame};
use futures_util::{SinkExt, StreamExt};
use log::{info, warn};
use serde_json::Value;
use std::future::Future;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{mpsc, Mutex};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::header::AUTHORIZATION;
use tokio_tungstenite::tungstenite::http::HeaderValue;
use tokio_tungstenite::tungstenite::Message;

const FIRST_RETRY: Duration = Duration::from_secs(1);
const LONGEST_RETRY: Duration = Duration::from_secs(60);

pub struct LiveTarget {
    pub url: String,
    pub token: String,
}

pub trait LiveAccess: Send + Sync + 'static {
    fn target(&self, fresh_token: bool) -> impl Future<Output = Result<Option<LiveTarget>>> + Send;
}

pub trait LiveEvents: Send + Sync + 'static {
    fn emit(&self, event: &str, payload: Value);
}

enum Command {
    Disconnect,
    Typing(String),
}

enum Ended {
    ByUs,
    NeedsFreshToken,
    Dropped,
}

#[derive(Default)]
pub struct LiveConnection {
    connected: Arc<AtomicBool>,
    commands: Mutex<Option<mpsc::Sender<Command>>>,
}

impl LiveConnection {
    pub fn is_connected(&self) -> bool {
        self.connected.load(Ordering::Relaxed)
    }

    pub async fn connect(&self, events: impl LiveEvents, access: Arc<impl LiveAccess>) -> Result<bool> {
        let mut commands = self.commands.lock().await;
        if commands.as_ref().is_some_and(|sender| !sender.is_closed()) {
            return Ok(true);
        }
        let Some(target) = access.target(false).await? else {
            return Ok(false);
        };
        let (sender, receiver) = mpsc::channel(32);
        *commands = Some(sender);
        tokio::spawn(run(events, access, target, self.connected.clone(), receiver));
        Ok(true)
    }

    pub async fn disconnect(&self) {
        if let Some(sender) = self.commands.lock().await.take() {
            let _ = sender.send(Command::Disconnect).await;
        }
    }

    pub async fn send_typing(&self, chat_id: String) -> Result<()> {
        if let Some(sender) = self.commands.lock().await.as_ref() {
            sender
                .send(Command::Typing(chat_id))
                .await
                .map_err(|e| AppError::Other(format!("Live connection is gone: {e}")))?;
        }
        Ok(())
    }
}

async fn run(
    events: impl LiveEvents,
    access: Arc<impl LiveAccess>,
    first: LiveTarget,
    connected: Arc<AtomicBool>,
    mut commands: mpsc::Receiver<Command>,
) {
    let mut target = Some(first);
    let mut fresh_token = false;
    let mut retry = FIRST_RETRY;
    loop {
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

async fn connect_once(
    events: &impl LiveEvents,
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

    let (stream, _) = tokio_tungstenite::connect_async(request)
        .await
        .map_err(|e| AppError::Other(format!("Live handshake failed: {e}")))?;
    info!("[Live] Connected");
    connected.store(true, Ordering::Relaxed);
    events.emit("live:connected", Value::Null);
    let (mut write, mut read) = stream.split();

    let ended = loop {
        tokio::select! {
            message = read.next() => match message {
                Some(Ok(Message::Text(text))) => {
                    if let Some((event, payload)) = parse_frame(&text).and_then(|(channel, payload)| app_event(channel, payload)) {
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
                _ => {}
            },
            command = commands.recv() => match command {
                Some(Command::Typing(chat_id)) => {
                    let _ = write.send(Message::Text(typing_frame(&chat_id).into())).await;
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
