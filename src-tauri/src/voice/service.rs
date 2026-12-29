use crate::error::{AppError, Result};
use crate::state::config_state::{PeerVoice, VoiceTuning};
use crate::state::state_manager::State;
use crate::voice::features::{CallFeatures, VoiceState};
use crate::voice::share::Shares;
use norisk_voice::audio::{AudioControls, AudioStarted, CaptureSink, MicTest, PlaybackSource, VoiceEngine};
use norisk_voice::audio_thread::{AudioThread, StreamRequest};
use norisk_voice::call::{CallEffect, CallMachine};
use norisk_voice::control::{SecretInfo, ServerControl, VoiceControl};
use norisk_voice::desktop;
use norisk_voice::session::{Session, SessionConfig, SessionEvent};
use norisk_voice::view::{VoiceDevices, VoiceView};
use serde_json::json;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex as StdMutex, MutexGuard, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter};
use tokio::sync::{mpsc, Mutex};
use uuid::Uuid;

const SPEAKING_POLL: Duration = Duration::from_millis(150);
const SPEAKING_HOLD_MS: u64 = 300;
const EXIT_TIMEOUT: Duration = Duration::from_millis(500);
const LEVEL_POLL: Duration = Duration::from_millis(50);
pub const BUSY: &str = "voice_busy";
pub const OFFLINE: &str = "voice_offline";
pub const DISABLED: &str = "voice_disabled";

static VOICE: OnceLock<VoiceService> = OnceLock::new();
static FRAMES: OnceLock<mpsc::UnboundedSender<(AppHandle, Inbound)>> = OnceLock::new();

enum Inbound {
    Frame(Vec<u8>),
    Reconnected,
    SignedOut,
    FlagsChanged,
    WatchOver(u64),
    AudioFailed(u64),
}

pub fn voice() -> &'static VoiceService {
    VOICE.get_or_init(VoiceService::new)
}

fn inbound(app: &AppHandle, message: Inbound) {
    let frames = FRAMES.get_or_init(|| {
        let (tx, mut rx) = mpsc::unbounded_channel::<(AppHandle, Inbound)>();
        tauri::async_runtime::spawn(async move {
            while let Some((app, message)) = rx.recv().await {
                if let Err(e) = voice().on_inbound(&app, message).await {
                    log::warn!("[Voice] Could not handle a voice frame: {e}");
                }
            }
        });
        tx
    });
    let _ = frames.send((app.clone(), message));
}

pub fn deliver(app: &AppHandle, body: Vec<u8>) {
    inbound(app, Inbound::Frame(body));
}

pub fn reconnected(app: &AppHandle) {
    inbound(app, Inbound::Reconnected);
}

pub fn signed_out(app: &AppHandle) {
    inbound(app, Inbound::SignedOut);
}

pub fn flags_changed(app: &AppHandle) {
    inbound(app, Inbound::FlagsChanged);
}

pub fn window_gone(label: &str) {
    if let Some(service) = VOICE.get() {
        service.shares.window_gone(label);
    }
}

pub fn shut_down() {
    let Some(service) = VOICE.get().filter(|_| State::initialized()) else { return };
    service.shares.close();
    let (done, finished) = std::sync::mpsc::channel();
    tauri::async_runtime::spawn(async move {
        let hang_up = async {
            let state = State::get().await?;
            let mut inner = service.inner.lock().await;
            let effects = inner.machine.hang_up();
            service.apply(None, &state, &mut inner, effects).await;
            Ok::<(), AppError>(())
        };
        let _ = done.send(matches!(tokio::time::timeout(EXIT_TIMEOUT, hang_up).await, Ok(Ok(()))));
    });
    if !finished.recv_timeout(EXIT_TIMEOUT * 2).unwrap_or(false) {
        log::warn!("[Voice] Could not hang up before exit");
    }
    service.audio.stop();
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

pub(super) fn lock<T>(mutex: &StdMutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[derive(Default)]
struct Inner {
    machine: CallMachine,
    session: Option<Arc<Session>>,
    generation: u64,
    audio_connected: bool,
    microphone: bool,
    recovered: u64,
    devices: Option<(Option<String>, Option<String>)>,
    tuning: Option<VoiceTuning>,
}

pub struct VoiceService {
    inner: Mutex<Inner>,
    engine: Arc<StdMutex<VoiceEngine>>,
    controls: Arc<AudioControls>,
    mic_test: Arc<StdMutex<MicTest>>,
    test_controls: Arc<AudioControls>,
    testing: AtomicBool,
    audio: AudioThread,
    generation: AtomicU64,
    members: StdMutex<Vec<Uuid>>,
    heard: StdMutex<HashMap<Uuid, u64>>,
    shares: Shares,
}

impl VoiceService {
    fn new() -> Self {
        let engine = VoiceEngine::new();
        let controls = engine.controls();
        let mic_test = MicTest::new();
        let test_controls = mic_test.controls();
        Self {
            mic_test: Arc::new(StdMutex::new(mic_test)),
            test_controls,
            testing: AtomicBool::new(false),
            inner: Mutex::default(),
            engine: Arc::new(StdMutex::new(engine)),
            controls,
            audio: AudioThread::default(),
            generation: AtomicU64::new(0),
            members: StdMutex::default(),
            heard: StdMutex::default(),
            shares: Shares::default(),
        }
    }

    pub async fn view(&self) -> VoiceState {
        Self::view_of(&*self.inner.lock().await)
    }

    fn view_of(inner: &Inner) -> VoiceState {
        let started = inner.session.is_some();
        let view = VoiceView { audio_connected: inner.audio_connected, microphone: !started || inner.microphone, ..VoiceView::of(&inner.machine) };
        CallFeatures::current().state_of(view)
    }

    pub fn shares(&self) -> &Shares {
        &self.shares
    }

    pub(super) async fn with_machine<T>(&self, read: impl FnOnce(&CallMachine) -> T) -> T {
        read(&self.inner.lock().await.machine)
    }

    pub async fn call(&self, app: &AppHandle, players: Vec<Uuid>) -> Result<()> {
        self.run_live(app, |m| m.call(players)).await
    }

    pub async fn call_chat(&self, app: &AppHandle, chat_id: String) -> Result<()> {
        self.run_live(app, |m| m.call_chat(chat_id)).await
    }

    pub async fn join(&self, app: &AppHandle, group: Uuid) -> Result<()> {
        self.run_live(app, |m| m.join(group)).await
    }

    pub async fn invite(&self, app: &AppHandle, players: Vec<Uuid>) -> Result<()> {
        self.run_live(app, |m| m.invite(players)).await
    }

    pub async fn take_over(&self, app: &AppHandle) -> Result<()> {
        self.run_live(app, CallMachine::take_over).await
    }

    pub async fn decline(&self, app: &AppHandle, group: Uuid) -> Result<()> {
        self.run(app, &*State::get().await?, |m| m.decline(group)).await;
        Ok(())
    }

    pub async fn hang_up(&self, app: &AppHandle) -> Result<()> {
        self.run(app, &*State::get().await?, CallMachine::hang_up).await;
        Ok(())
    }

    pub async fn set_muted(&self, app: &AppHandle, muted: bool) -> Result<()> {
        self.run(app, &*State::get().await?, |m| m.set_muted(muted)).await;
        Ok(())
    }

    pub async fn set_deafened(&self, app: &AppHandle, deafened: bool) -> Result<()> {
        self.run(app, &*State::get().await?, |m| m.set_deafened(deafened)).await;
        Ok(())
    }

    async fn on_inbound(&self, app: &AppHandle, message: Inbound) -> Result<()> {
        let state = State::get().await?;
        match message {
            Inbound::Reconnected => {
                let account = state.minecraft_account_manager_v2.get_active_account().await.ok().flatten().map(|a| a.id);
                self.run(app, &state, |m| {
                    let mut effects = account.map(|id| m.switch_account(id)).unwrap_or_default();
                    effects.extend(m.reconnected());
                    effects
                })
                .await;
            }
            Inbound::FlagsChanged => self.run(app, &state, |m| if CallFeatures::current().voice { Vec::new() } else { m.hang_up() }).await,
            Inbound::SignedOut => self.run(app, &state, CallMachine::disconnected).await,
            Inbound::WatchOver(id) => self.run(app, &state, |m| m.watch_over(id)).await,
            Inbound::AudioFailed(generation) => self.recover_audio(app, generation).await,
            Inbound::Frame(body) => match ServerControl::decode(&body) {
                Ok(Some(ServerControl::ShareToken(token))) => self.shares.on_token(token),
                Ok(Some(ServerControl::ShareError { group, reason })) => self.shares.on_error(group, &reason),
                Ok(Some(message)) => self.run(app, &state, |m| m.server(message)).await,
                Ok(None) => {}
                Err(e) => return Err(AppError::Other(format!("Broken voice frame: {e}"))),
            },
        }
        Ok(())
    }

    async fn run_live(&self, app: &AppHandle, step: impl FnOnce(&mut CallMachine) -> Vec<CallEffect>) -> Result<()> {
        if !CallFeatures::current().voice {
            return Err(AppError::Other(DISABLED.into()));
        }
        let state = State::get().await?;
        if !state.live.is_connected().await {
            return Err(AppError::Other(OFFLINE.into()));
        }
        self.run(app, &state, step).await;
        Ok(())
    }

    async fn run(&self, app: &AppHandle, state: &State, step: impl FnOnce(&mut CallMachine) -> Vec<CallEffect>) {
        let mut inner = self.inner.lock().await;
        if inner.machine.me().is_nil() {
            if let Ok(Some(account)) = state.minecraft_account_manager_v2.get_active_account().await {
                inner.machine.switch_account(account.id);
            }
        }
        let effects = step(&mut inner.machine);
        self.apply(Some(app), state, &mut inner, effects).await;
        let (muted, deafened) = inner.machine.status();
        self.controls.set_muted(muted);
        self.controls.set_deafened(deafened);
        self.forget_departed(&inner.machine);
        self.shares.follow(app, state, &inner.machine);
        let _ = app.emit("voice:state", Self::view_of(&inner));
    }

    fn forget_departed(&self, machine: &CallMachine) {
        let me = machine.me();
        let members: Vec<Uuid> =
            machine.current_call().map(|call| call.members.iter().map(|m| m.player).filter(|p| *p != me).collect()).unwrap_or_default();
        let mut engine = lock(&self.engine);
        for speaker in engine.speakers() {
            if !members.contains(&speaker) {
                engine.remove_speaker(speaker);
            }
        }
        lock(&self.heard).retain(|player, _| members.contains(player));
        *lock(&self.members) = members;
    }

    async fn apply(&self, app: Option<&AppHandle>, state: &State, inner: &mut Inner, effects: Vec<CallEffect>) {
        let control = VoiceControl::new(&state.live);
        for effect in effects {
            let sent = match effect {
                CallEffect::StartAudio(info) => {
                    if self.testing.swap(false, Ordering::SeqCst) {
                        if let Some(app) = app {
                            let _ = app.emit("voice:mic_test", false);
                        }
                    }
                    self.stop_audio(inner);
                    if let Some(app) = app {
                        let devices = self.chosen_devices(state, inner).await;
                        tauri::async_runtime::spawn(start_audio(app.clone(), inner.generation, info, devices));
                    }
                    true
                }
                CallEffect::StopAudio => {
                    self.stop_audio(inner);
                    true
                }
                CallEffect::Watch { id, after } => {
                    if let Some(app) = app.cloned() {
                        tauri::async_runtime::spawn(async move {
                            tokio::time::sleep(after).await;
                            inbound(&app, Inbound::WatchOver(id));
                        });
                    }
                    true
                }
                CallEffect::Ended(reason) => {
                    if let Some(app) = app {
                        let _ = app.emit("voice:ended", json!({ "reason": reason.as_str() }));
                    }
                    true
                }
                CallEffect::Missed(ring) => {
                    if let Some(app) = app.filter(|_| CallFeatures::current().voice) {
                        let _ = app.emit("voice:missed", json!({ "from": ring.from, "name": ring.from_name }));
                    }
                    true
                }
                CallEffect::NoAnswer(players) => {
                    if let Some(app) = app {
                        let _ = app.emit("voice:no_answer", json!({ "players": players }));
                    }
                    true
                }
                request => {
                    let name = state.minecraft_account_manager_v2.get_active_account().await.ok().flatten().map(|a| a.username).unwrap_or_default();
                    request.request(&name).is_some_and(|message| control.send(&message))
                }
            };
            if !sent {
                log::warn!("[Voice] Could not send a voice control frame");
            }
        }
    }

    fn sinks(&self, session: &Arc<Session>) -> (CaptureSink, PlaybackSource) {
        let (capture_engine, playback_engine, session) = (self.engine.clone(), self.engine.clone(), session.clone());
        let capture: CaptureSink = Box::new(move |pcm| {
            let packets = lock(&capture_engine).capture(pcm);
            for packet in packets {
                session.send_mic(packet, false);
            }
        });
        let playback: PlaybackSource = Box::new(move |out| lock(&playback_engine).render(out));
        (capture, playback)
    }

    async fn start_streams(&self, app: &AppHandle, generation: u64, (input, output): (Option<String>, Option<String>), session: &Arc<Session>) -> Option<AudioStarted> {
        let (capture, playback) = self.sinks(session);
        let failed = app.clone();
        let on_failure = Arc::new(move || inbound(&failed, Inbound::AudioFailed(generation)));
        match self.audio.start(StreamRequest { input, output, capture, playback, on_failure }).await {
            Ok(started) => Some(started),
            Err(e) => {
                log::warn!("[Voice] Could not start audio devices: {e}");
                let _ = app.emit("voice:audio_error", e.to_string());
                None
            }
        }
    }

    async fn adopt_streams(&self, app: &AppHandle, generation: u64, started: Option<AudioStarted>) {
        let mut inner = self.inner.lock().await;
        if inner.generation == generation {
            inner.microphone = started.is_some_and(|s| s.microphone);
            let _ = app.emit("voice:state", Self::view_of(&inner));
        }
    }

    async fn recover_audio(&self, app: &AppHandle, generation: u64) {
        let session = {
            let mut inner = self.inner.lock().await;
            if inner.generation != generation || inner.recovered == generation {
                return;
            }
            inner.recovered = generation;
            inner.session.clone()
        };
        let Some(session) = session else { return };
        let _ = app.emit("voice:audio_error", "device lost");
        let started = self.start_streams(app, generation, (None, None), &session).await;
        self.adopt_streams(app, generation, started).await;
    }

    fn stop_audio(&self, inner: &mut Inner) {
        if let Some(session) = inner.session.take() {
            session.close();
        }
        self.audio.stop();
        inner.generation += 1;
        self.generation.store(inner.generation, Ordering::SeqCst);
        inner.audio_connected = false;
        inner.microphone = false;
        lock(&self.heard).clear();
    }

    async fn chosen_devices(&self, state: &State, inner: &mut Inner) -> (Option<String>, Option<String>) {
        if inner.devices.is_none() || inner.tuning.is_none() {
            let voice = state.config_manager.get_config().await.voice;
            inner.devices.get_or_insert((voice.input_device, voice.output_device));
            if inner.tuning.is_none() {
                let tuning = voice.tuning.clamped();
                inner.tuning = Some(tuning);
                self.apply_tuning(tuning);
                let mut engine = lock(&self.engine);
                for (player, peer) in voice.peers {
                    engine.set_peer_gain(player, peer.clamped().gain());
                }
            }
        }
        inner.devices.clone().unwrap_or_default()
    }

    fn apply_tuning(&self, tuning: VoiceTuning) {
        for controls in [&self.controls, &self.test_controls] {
            controls.set_input_gain(f32::from(tuning.input_volume) / 100.0);
            controls.set_output_gain(f32::from(tuning.output_volume) / 100.0);
            controls.set_noise_suppression(tuning.noise_suppression);
            controls.set_threshold_db(f32::from(tuning.threshold_db));
        }
    }

    pub async fn tuning(&self) -> Result<VoiceTuning> {
        let state = State::get().await?;
        let mut inner = self.inner.lock().await;
        self.chosen_devices(&state, &mut inner).await;
        Ok(inner.tuning.unwrap_or_default())
    }

    pub async fn set_tuning(&self, tuning: VoiceTuning) -> Result<()> {
        let tuning = tuning.clamped();
        let state = State::get().await?;
        {
            let mut inner = self.inner.lock().await;
            self.chosen_devices(&state, &mut inner).await;
            inner.tuning = Some(tuning);
            self.apply_tuning(tuning);
        }
        let mut config = state.config_manager.get_config().await;
        config.voice.tuning = tuning;
        state.config_manager.set_config(config).await
    }

    pub async fn peers(&self) -> Result<HashMap<Uuid, PeerVoice>> {
        let state = State::get().await?;
        Ok(state.config_manager.get_config().await.voice.peers)
    }

    pub async fn set_peer(&self, player: Uuid, peer: PeerVoice) -> Result<()> {
        let peer = peer.clamped();
        let state = State::get().await?;
        {
            let mut inner = self.inner.lock().await;
            self.chosen_devices(&state, &mut inner).await;
            lock(&self.engine).set_peer_gain(player, peer.gain());
        }
        let mut config = state.config_manager.get_config().await;
        config.voice.set_peer(player, peer);
        state.config_manager.set_config(config).await
    }

    pub async fn start_mic_test(&self, app: &AppHandle) -> Result<()> {
        let state = State::get().await?;
        let (generation, devices) = {
            let mut inner = self.inner.lock().await;
            if inner.session.is_some() || inner.machine.link().holds_voice() {
                return Err(AppError::Other(BUSY.into()));
            }
            let devices = self.chosen_devices(&state, &mut inner).await;
            if self.testing.swap(true, Ordering::SeqCst) {
                return Ok(());
            }
            (inner.generation, devices)
        };
        if let Err(e) = self.start_test_streams(app, devices).await {
            self.testing.store(false, Ordering::SeqCst);
            return Err(e);
        }
        if !self.testing.load(Ordering::SeqCst) {
            if self.is_current(generation) {
                self.audio.stop();
            }
            return Ok(());
        }
        let _ = app.emit("voice:mic_test", true);
        tauri::async_runtime::spawn(meter(app.clone()));
        Ok(())
    }

    async fn start_test_streams(&self, app: &AppHandle, (input, output): (Option<String>, Option<String>)) -> Result<()> {
        let (capture_test, playback_test) = (self.mic_test.clone(), self.mic_test.clone());
        let capture: CaptureSink = Box::new(move |pcm| lock(&capture_test).capture(pcm));
        let playback: PlaybackSource = Box::new(move |out| lock(&playback_test).render(out));
        let failed = app.clone();
        let on_failure = Arc::new(move || {
            let failed = failed.clone();
            tauri::async_runtime::spawn(async move { voice().stop_mic_test(&failed).await });
        });
        match self.audio.start(StreamRequest { input, output, capture, playback, on_failure }).await {
            Ok(started) if started.microphone => Ok(()),
            Ok(_) => {
                self.audio.stop();
                Err(AppError::Other("no microphone".into()))
            }
            Err(e) => Err(AppError::Other(e.to_string())),
        }
    }

    pub async fn stop_mic_test(&self, app: &AppHandle) {
        let inner = self.inner.lock().await;
        if self.testing.swap(false, Ordering::SeqCst) {
            if inner.session.is_none() {
                self.audio.stop();
            }
            let _ = app.emit("voice:mic_test", false);
        }
    }

    pub async fn devices(&self) -> Result<VoiceDevices> {
        let state = State::get().await?;
        let (input, output) = {
            let mut inner = self.inner.lock().await;
            self.chosen_devices(&state, &mut inner).await
        };
        let (inputs, outputs) = tokio::task::spawn_blocking(|| (desktop::input_devices(), desktop::output_devices()))
            .await
            .map_err(|e| AppError::Other(format!("Could not list audio devices: {e}")))?;
        Ok(VoiceDevices { inputs: inputs.into_iter().map(Into::into).collect(), outputs: outputs.into_iter().map(Into::into).collect(), input, output })
    }

    pub async fn set_devices(&self, app: &AppHandle, input: Option<String>, output: Option<String>) -> Result<()> {
        let state = State::get().await?;
        let (generation, session) = {
            let mut inner = self.inner.lock().await;
            inner.devices = Some((input.clone(), output.clone()));
            (inner.generation, inner.session.clone())
        };
        if self.testing.load(Ordering::SeqCst) {
            if let Err(e) = self.start_test_streams(app, (input.clone(), output.clone())).await {
                log::warn!("[Voice] Could not restart the mic test: {e}");
                self.stop_mic_test(app).await;
            }
        } else if let Some(session) = session {
            let started = self.start_streams(app, generation, (input.clone(), output.clone()), &session).await;
            self.adopt_streams(app, generation, started).await;
        }
        let mut config = state.config_manager.get_config().await;
        config.voice.input_device = input;
        config.voice.output_device = output;
        state.config_manager.set_config(config).await
    }

    fn is_current(&self, generation: u64) -> bool {
        self.generation.load(Ordering::SeqCst) == generation
    }

    async fn set_audio_connected(&self, app: &AppHandle, generation: u64, connected: bool) {
        let mut inner = self.inner.lock().await;
        if inner.generation == generation && inner.audio_connected != connected {
            inner.audio_connected = connected;
            let _ = app.emit("voice:state", Self::view_of(&inner));
        }
    }

    fn speaking_peers(&self) -> Vec<Uuid> {
        let now = now_ms();
        let mut peers: Vec<Uuid> = lock(&self.heard).iter().filter(|(_, at)| now.saturating_sub(**at) < SPEAKING_HOLD_MS).map(|(p, _)| *p).collect();
        peers.sort();
        peers
    }
}

async fn start_audio(app: AppHandle, generation: u64, info: SecretInfo, devices: (Option<String>, Option<String>)) {
    let service = voice();
    let config = SessionConfig::new(info.server_address(), info.player, info.secret);
    let (session, events) = match Session::start(config).await {
        Ok(started) => started,
        Err(e) => {
            log::warn!("[Voice] Could not open the voice session: {e}");
            let _ = app.emit("voice:audio_error", e.to_string());
            return;
        }
    };
    let session = Arc::new(session);
    if !service.is_current(generation) {
        session.close();
        return;
    }
    let started = service.start_streams(&app, generation, devices, &session).await;
    let mut inner = service.inner.lock().await;
    if inner.generation != generation || !inner.machine.link().holds_voice() {
        session.close();
        if inner.session.is_none() {
            service.audio.stop();
        }
        return;
    }
    inner.session = Some(session);
    inner.microphone = started.is_some_and(|s| s.microphone);
    let _ = app.emit("voice:state", VoiceService::view_of(&inner));
    drop(inner);
    tauri::async_runtime::spawn(pump(app, generation, events));
}

async fn pump(app: AppHandle, generation: u64, mut events: mpsc::Receiver<SessionEvent>) {
    let service = voice();
    let mut tick = tokio::time::interval(SPEAKING_POLL);
    let mut last = (false, Vec::new());
    loop {
        tokio::select! {
            event = events.recv() => match event {
                Some(SessionEvent::Audio(audio)) => {
                    if service.is_current(generation) && lock(&service.members).contains(&audio.sender) {
                        if !service.controls.is_deafened() {
                            lock(&service.heard).insert(audio.sender, now_ms());
                        }
                        lock(&service.engine).receive(audio.sender, audio.seq, audio.data);
                    }
                }
                Some(SessionEvent::Connected) => service.set_audio_connected(&app, generation, true).await,
                Some(SessionEvent::Reconnecting) => service.set_audio_connected(&app, generation, false).await,
                None => break,
            },
            _ = tick.tick() => {
                if !service.is_current(generation) {
                    break;
                }
                let now = (service.controls.is_transmitting(), service.speaking_peers());
                if now != last {
                    let _ = app.emit("voice:speaking", json!({ "me": now.0, "peers": now.1 }));
                    last = now;
                }
            }
        }
    }
    if service.is_current(generation) {
        let _ = app.emit("voice:speaking", json!({ "me": false, "peers": [] }));
    }
}

async fn meter(app: AppHandle) {
    let service = voice();
    let mut tick = tokio::time::interval(LEVEL_POLL);
    while service.testing.load(Ordering::SeqCst) {
        tick.tick().await;
        let _ = app.emit("voice:level", service.test_controls.level_db());
    }
}
