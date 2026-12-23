use crate::error::CommandError;
use crate::feature_flags;
use crate::state::state_manager::State;
use crate::utils::{friends_window, main_window};
use crate::voice::service::{lock, voice};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, RgbaImage};
use norisk_share::{Availability, Quality, RemoteWatch, Share, SourceId, Thumbnail};
use norisk_voice::call::{CallMachine, Link};
use norisk_voice::control::{ClientControl, ShareToken, VoiceControl};
use serde::Serialize;
use serde_json::json;
use std::collections::HashMap;
use std::sync::Mutex as StdMutex;
use std::time::Duration;
use tauri::{AppHandle, Emitter};
use tokio::sync::{oneshot, Mutex, OnceCell};
use uuid::Uuid;

const FLAG: &str = "calls.screen-share";
const OWN_EVENT: &str = "voice:share";
const WATCH_ENDED_EVENT: &str = "voice:watch_ended";
const MAX_SHARES: usize = 4;
const TOKEN_TIMEOUT: Duration = Duration::from_secs(5);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(20);
const SHARE_POLL: Duration = Duration::from_millis(200);
const THUMBNAIL_SIZE: (u32, u32) = (320, 180);
const THUMBNAIL_QUALITY: u8 = 80;
const THUMBNAIL_TIMEOUT: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    Disabled,
    Platform,
    Capture,
    Encoder,
    Full,
    Gone,
    ServerLost,
    Unavailable,
    Ended,
}

impl Reason {
    pub fn key(self) -> &'static str {
        match self {
            Self::Disabled => "disabled",
            Self::Platform => "platform",
            Self::Capture => "capture",
            Self::Encoder => "encoder",
            Self::Full => "full",
            Self::Gone => "gone",
            Self::ServerLost => "server_lost",
            Self::Unavailable => "unavailable",
            Self::Ended => "ended",
        }
    }

    pub fn of_server(reason: &str) -> Self {
        match reason {
            "full" => Self::Full,
            "server_lost" => Self::ServerLost,
            _ => Self::Unavailable,
        }
    }
}

impl From<Reason> for CommandError {
    fn from(reason: Reason) -> Self {
        Self { message: reason.key().into(), kind: "ScreenShare".into(), translatable_key: None, args: None, status: None }
    }
}

type Result<T> = std::result::Result<T, Reason>;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShareAvailability {
    can_send: bool,
    reason: Option<Reason>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum SourceKind {
    Window,
    Screen,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShareSource {
    pub id: String,
    pub kind: SourceKind,
    pub title: String,
    pub is_minecraft: bool,
}

impl From<norisk_share::ShareSource> for ShareSource {
    fn from(source: norisk_share::ShareSource) -> Self {
        Self {
            id: source.id.key(),
            kind: match source.id {
                SourceId::Window { .. } => SourceKind::Window,
                SourceId::Screen(_) => SourceKind::Screen,
            },
            title: source.title,
            is_minecraft: source.id.is_minecraft(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum SharePhase {
    Idle,
    Starting,
    Live,
}

#[derive(Debug, Clone, Serialize)]
pub struct OwnShare {
    phase: SharePhase,
    source: Option<ShareSource>,
    quality: &'static str,
    failure: Option<Reason>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Watched {
    watch: String,
    answer: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    Share,
    Watch,
}

impl Role {
    fn key(self) -> &'static str {
        match self {
            Self::Share => "share",
            Self::Watch => "watch",
        }
    }
}

struct Question {
    group: Uuid,
    sharer: Uuid,
    role: Role,
    answer: oneshot::Sender<Result<ShareToken>>,
}

struct Own {
    group: Uuid,
    source: ShareSource,
    share: Option<Share>,
}

struct Watching {
    window: String,
    group: Uuid,
    sharer: Uuid,
    _remote: RemoteWatch,
}

#[derive(Debug, Clone, Copy)]
pub struct Standing {
    pub is_enabled: bool,
    pub is_joined: bool,
    pub is_listed: bool,
    pub is_sending: bool,
    pub is_live: bool,
}

impl Standing {
    pub fn lost(self, reason: Reason) -> Option<Reason> {
        match reason {
            _ if !self.is_enabled => Some(Reason::Disabled),
            _ if !self.is_joined => Some(Reason::Ended),
            _ if self.is_listed || !self.is_sending => None,
            Reason::Ended if !self.is_live => Some(Reason::Unavailable),
            reason => Some(reason),
        }
    }
}

struct Desk {
    own: Option<Own>,
    turn: u64,
    is_live: bool,
    quality: Quality,
    failure: Option<Reason>,
    watches: HashMap<String, Watching>,
    page_loads: HashMap<String, u64>,
    server_lost: bool,
}

impl Default for Desk {
    fn default() -> Self {
        Self {
            own: None,
            turn: 0,
            is_live: false,
            quality: Quality::Hd30,
            failure: None,
            watches: HashMap::new(),
            page_loads: HashMap::new(),
            server_lost: false,
        }
    }
}

impl Desk {
    fn view(&self) -> OwnShare {
        OwnShare {
            phase: match &self.own {
                None => SharePhase::Idle,
                Some(_) if self.is_live => SharePhase::Live,
                Some(_) => SharePhase::Starting,
            },
            source: self.own.as_ref().map(|own| own.source.clone()),
            quality: self.quality.key(),
            failure: self.failure,
        }
    }

    fn replace_own(&mut self, own: Option<Own>, failure: Option<Reason>) -> Option<Own> {
        self.turn += 1;
        self.is_live = false;
        self.failure = failure;
        std::mem::replace(&mut self.own, own)
    }

    fn take_watches(&mut self, gone: impl Fn(&Watching) -> bool) -> Vec<String> {
        let ended: Vec<String> = self.watches.iter().filter(|(_, watching)| gone(watching)).map(|(id, _)| id.clone()).collect();
        for id in &ended {
            self.watches.remove(id);
        }
        ended
    }

    fn lost_own(&self, joined: Option<Uuid>, is_listed: impl Fn(&Own) -> bool, reason: Reason) -> Option<Reason> {
        let own = self.own.as_ref()?;
        let standing = Standing {
            is_enabled: is_enabled(),
            is_joined: joined == Some(own.group),
            is_listed: is_listed(own),
            is_sending: own.share.is_some(),
            is_live: self.is_live,
        };
        standing.lost(reason)
    }

    fn page_load(&self, window: &str) -> u64 {
        self.page_loads.get(window).copied().unwrap_or_default()
    }
}

#[derive(Default)]
pub struct Shares {
    asking: Mutex<()>,
    question: StdMutex<Option<Question>>,
    desk: StdMutex<Desk>,
}

pub fn is_enabled() -> bool {
    feature_flags::snapshot().is_on_or(FLAG, cfg!(debug_assertions))
}

async fn system_block() -> Option<Reason> {
    static READY: OnceCell<()> = OnceCell::const_new();
    READY
        .get_or_try_init(|| async {
            match tokio::task::spawn_blocking(norisk_share::availability).await {
                Ok(Availability::Ready) => Ok(()),
                Ok(Availability::Platform) => Err(Reason::Platform),
                Ok(Availability::Capture) => Err(Reason::Capture),
                Ok(Availability::Encoder) | Err(_) => Err(Reason::Encoder),
            }
        })
        .await
        .err()
}

pub async fn availability() -> ShareAvailability {
    let reason = if is_enabled() { system_block().await } else { Some(Reason::Disabled) };
    ShareAvailability { can_send: reason.is_none(), reason }
}

pub fn require_call_window(label: &str) -> Result<()> {
    if main_window::is_main(label) || friends_window::is_friends_or_chat(label) {
        return Ok(());
    }
    log::warn!("[Voice] Refused a screen share command from window '{label}'");
    Err(Reason::Unavailable)
}

async fn is_in_call() -> bool {
    voice().with_machine(|m| joined_call(m, is_enabled()).is_some()).await
}

pub async fn sources() -> Vec<ShareSource> {
    if !is_in_call().await {
        return Vec::new();
    }
    let listed = tokio::task::spawn_blocking(|| norisk_share::list_sources(None)).await.unwrap_or_default();
    listed.into_iter().map(ShareSource::from).collect()
}

pub async fn thumbnail(source: &str) -> Option<String> {
    let id = SourceId::parse(source)?;
    if !is_in_call().await {
        return None;
    }
    let drawn = tokio::task::spawn_blocking(move || norisk_share::thumbnail(id, THUMBNAIL_SIZE).and_then(data_url));
    tokio::time::timeout(THUMBNAIL_TIMEOUT, drawn).await.ok()?.ok()?
}

pub fn data_url(thumbnail: Thumbnail) -> Option<String> {
    let image = RgbaImage::from_raw(thumbnail.width, thumbnail.height, thumbnail.rgba)?;
    let mut jpeg = Vec::new();
    DynamicImage::ImageRgba8(image).to_rgb8().write_with_encoder(JpegEncoder::new_with_quality(&mut jpeg, THUMBNAIL_QUALITY)).ok()?;
    Some(format!("data:image/jpeg;base64,{}", STANDARD.encode(jpeg)))
}

pub fn joined_call(machine: &CallMachine, is_enabled: bool) -> Option<(Uuid, Vec<Uuid>)> {
    let Link::InCall(group) = *machine.link() else { return None };
    if !is_enabled {
        return None;
    }
    let sharers = machine.current_call().map(|call| call.sharers.iter().map(|s| s.player).collect()).unwrap_or_default();
    Some((group, sharers))
}

impl Shares {
    pub fn own(&self) -> OwnShare {
        lock(&self.desk).view()
    }

    pub async fn start(&self, app: &AppHandle, source: &str, quality: &str) -> Result<()> {
        if let Some(reason) = availability().await.reason {
            return Err(reason);
        }
        let quality = Quality::parse(quality).ok_or(Reason::Unavailable)?;
        let id = SourceId::parse(source).ok_or(Reason::Gone)?;
        let (me, group, sharers) = voice().with_machine(|m| joined_call(m, is_enabled()).map(|(group, sharers)| (m.me(), group, sharers))).await.ok_or(Reason::Unavailable)?;
        let source = sources().await.into_iter().find(|listed| listed.id == source).ok_or(Reason::Gone)?;
        if sharers.iter().filter(|sharer| **sharer != me).count() >= MAX_SHARES {
            return Err(Reason::Full);
        }
        self.stop(app).await;
        let turn = {
            let mut desk = lock(&self.desk);
            desk.quality = quality;
            desk.replace_own(Some(Own { group, source, share: None }), None);
            let _ = app.emit(OWN_EVENT, desk.view());
            desk.turn
        };
        match self.ask(group, me, Role::Share).await {
            Ok(token) => {
                let state = State::get().await.map_err(|_| Reason::Unavailable)?;
                self.send(app, &state, turn, id, token);
                Ok(())
            }
            Err(reason) => {
                self.fail(app, turn, reason).await;
                Err(reason)
            }
        }
    }

    fn send(&self, app: &AppHandle, state: &State, turn: u64, source: SourceId, token: ShareToken) {
        let mut desk = lock(&self.desk);
        if desk.turn != turn {
            if desk.own.is_none() {
                tell_stopped(state, token.group);
            }
            return;
        }
        let quality = desk.quality;
        let Some(own) = desk.own.as_mut() else { return };
        own.share = Some(Share::start(&token.url, &token.group.to_string(), &token.token, source, quality));
        tauri::async_runtime::spawn(follow_own(app.clone(), turn));
    }

    pub fn set_quality(&self, app: &AppHandle, quality: &str) -> Result<()> {
        let quality = Quality::parse(quality).ok_or(Reason::Unavailable)?;
        let mut desk = lock(&self.desk);
        desk.quality = quality;
        if let Some(share) = desk.own.as_ref().and_then(|own| own.share.as_ref()) {
            share.set_quality(quality);
        }
        let _ = app.emit(OWN_EVENT, desk.view());
        Ok(())
    }

    pub async fn stop(&self, app: &AppHandle) {
        self.end_and_tell(app, None, None).await;
    }

    async fn fail(&self, app: &AppHandle, turn: u64, reason: Reason) {
        log::info!("[Voice] Screen share stopped: {}", reason.key());
        self.end_and_tell(app, Some(turn), Some(reason)).await;
    }

    async fn end_and_tell(&self, app: &AppHandle, turn: Option<u64>, failure: Option<Reason>) {
        let own = self.end_own(app, turn, failure);
        if let Ok(state) = State::get().await {
            if let Some(own) = own {
                tell_stopped(&state, own.group);
            }
        }
    }

    fn end_own(&self, app: &AppHandle, turn: Option<u64>, failure: Option<Reason>) -> Option<Own> {
        let mut desk = lock(&self.desk);
        desk.own.as_ref().filter(|_| turn.is_none_or(|turn| turn == desk.turn))?;
        let own = desk.replace_own(None, failure);
        let _ = app.emit(OWN_EVENT, desk.view());
        own
    }

    async fn ask(&self, group: Uuid, sharer: Uuid, role: Role) -> Result<ShareToken> {
        let _turn = self.asking.lock().await;
        let state = State::get().await.map_err(|_| Reason::Unavailable)?;
        let (answer, answered) = oneshot::channel();
        *lock(&self.question) = Some(Question { group, sharer, role, answer });
        let request = match role {
            Role::Share => ClientControl::ShareStart(group),
            Role::Watch => ClientControl::ShareWatch { group, sharer },
        };
        let token = if VoiceControl::new(&state.live).send(&request) {
            tokio::time::timeout(TOKEN_TIMEOUT, answered).await
        } else {
            Ok(Ok(Err(Reason::Unavailable)))
        };
        *lock(&self.question) = None;
        token.ok().and_then(std::result::Result::ok).unwrap_or(Err(Reason::Unavailable))
    }

    pub fn on_token(&self, token: ShareToken) {
        let mut question = lock(&self.question);
        if question.as_ref().is_some_and(|q| q.group == token.group && q.sharer == token.sharer && q.role.key() == token.role) {
            if let Some(question) = question.take() {
                let _ = question.answer.send(Ok(token));
            }
        }
    }

    pub fn on_error(&self, group: Uuid, reason: &str) {
        let reason = Reason::of_server(reason);
        if reason == Reason::ServerLost {
            lock(&self.desk).server_lost = true;
        }
        let mut question = lock(&self.question);
        if question.as_ref().is_some_and(|q| q.group == group) {
            if let Some(question) = question.take() {
                let _ = question.answer.send(Err(reason));
            }
        }
    }

    pub async fn watch(&self, app: &AppHandle, window: &str, sharer: Uuid, offer: String) -> Result<Watched> {
        if !is_enabled() {
            return Err(Reason::Disabled);
        }
        let page_load = lock(&self.desk).page_load(window);
        let group = voice().with_machine(|m| joined_call(m, is_enabled()).filter(|(_, sharers)| sharers.contains(&sharer)).map(|(group, _)| group)).await.ok_or(Reason::Ended)?;
        let token = self.ask(group, sharer, Role::Watch).await?;
        let (remote, answer) = tokio::task::spawn_blocking(move || RemoteWatch::open(&token.url, &group.to_string(), &token.token, &offer))
            .await
            .map_err(|_| Reason::Unavailable)?
            .map_err(|e| {
                log::warn!("[Voice] Could not watch a screen share: {e}");
                Reason::Unavailable
            })?;
        let watching = Watching { window: window.to_owned(), group, sharer, _remote: remote };
        voice().with_machine(|m| self.keep(app, m, watching, page_load)).await.map(|watch| Watched { watch, answer }).ok_or(Reason::Ended)
    }

    fn keep(&self, app: &AppHandle, machine: &CallMachine, watching: Watching, page_load: u64) -> Option<String> {
        let still_shared = joined_call(machine, is_enabled()).is_some_and(|(group, sharers)| group == watching.group && sharers.contains(&watching.sharer));
        let mut desk = lock(&self.desk);
        if !still_shared || desk.page_load(&watching.window) != page_load {
            return None;
        }
        let replaced = desk.take_watches(|old| old.sharer == watching.sharer);
        let id = Uuid::new_v4().to_string();
        desk.watches.insert(id.clone(), watching);
        drop(desk);
        tell_ended(app, replaced, Reason::Ended);
        Some(id)
    }

    pub fn unwatch(&self, watch: &str) {
        lock(&self.desk).watches.remove(watch);
    }

    pub fn window_gone(&self, window: &str) {
        let mut desk = lock(&self.desk);
        *desk.page_loads.entry(window.to_owned()).or_default() += 1;
        desk.take_watches(|watching| watching.window == window);
    }

    pub fn follow(&self, app: &AppHandle, state: &State, machine: &CallMachine) {
        let call = joined_call(machine, is_enabled());
        let is_shared = |group: Uuid, sharer: &Uuid| call.as_ref().is_some_and(|(joined, sharers)| *joined == group && sharers.contains(sharer));
        let (ended, reason, lost, turn) = {
            let mut desk = lock(&self.desk);
            let reason = if std::mem::take(&mut desk.server_lost) { Reason::ServerLost } else { Reason::Ended };
            let ended = desk.take_watches(|watching| !is_shared(watching.group, &watching.sharer));
            let lost = desk.lost_own(call.as_ref().map(|(group, _)| *group), |own| is_shared(own.group, &machine.me()), reason);
            (ended, reason, lost, desk.turn)
        };
        tell_ended(app, ended, reason);
        if let Some(reason) = lost {
            let own = self.end_own(app, Some(turn), Some(reason).filter(|reason| *reason != Reason::Ended));
            if reason == Reason::Disabled || matches!(machine.link(), Link::Moved { .. }) {
                if let Some(own) = own {
                    tell_stopped(state, own.group);
                }
            }
        }
    }

    pub fn close(&self) {
        let mut desk = lock(&self.desk);
        desk.replace_own(None, None);
        desk.watches.clear();
    }
}

fn tell_stopped(state: &State, group: Uuid) {
    VoiceControl::new(&state.live).send(&ClientControl::ShareStop(group));
}

fn tell_ended(app: &AppHandle, watches: Vec<String>, reason: Reason) {
    for watch in watches {
        let _ = app.emit(WATCH_ENDED_EVENT, json!({ "watch": watch, "reason": reason }));
    }
}

async fn follow_own(app: AppHandle, turn: u64) {
    let shares = voice().shares();
    let started = tokio::time::Instant::now();
    loop {
        tokio::time::sleep(SHARE_POLL).await;
        let failure = {
            let mut desk = lock(&shares.desk);
            let Some(share) = desk.own.as_ref().filter(|_| desk.turn == turn).and_then(|own| own.share.as_ref()) else { return };
            let is_connected = share.is_connected();
            if share.lost_source() {
                Some(Reason::Gone)
            } else if !share.is_running() || !is_connected && started.elapsed() > CONNECT_TIMEOUT {
                Some(Reason::Unavailable)
            } else {
                if is_connected && !desk.is_live {
                    desk.is_live = true;
                    let _ = app.emit(OWN_EVENT, desk.view());
                }
                None
            }
        };
        if let Some(reason) = failure {
            return shares.fail(&app, turn, reason).await;
        }
    }
}
