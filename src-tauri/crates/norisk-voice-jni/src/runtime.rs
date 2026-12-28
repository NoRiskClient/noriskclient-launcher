use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use norisk_voice::audio::{AudioControls, AudioDevice, AudioStarted, CaptureSink, MicTest, PlaybackSource, TransmitMode, VoiceEngine};
use norisk_voice::audio_thread::{AudioThread, StreamRequest};
use norisk_voice::call::{CallEffect, CallMachine};
use norisk_voice::control::{CallEndReason, ClientControl, SecretInfo, ServerControl, ShareToken};
use norisk_voice::desktop::{input_devices, output_devices};
use norisk_voice::game_control::{ControlInput, GameControl, GameControlEvent};
use norisk_voice::session::{IncomingAudio, Session, SessionConfig, SessionEvent};
use norisk_voice::view::VoiceView;
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};
use tokio::time::Instant;
use uuid::Uuid;

const SPEAKING_POLL: Duration = Duration::from_millis(100);
const SPEAKING_HOLD: Duration = Duration::from_millis(300);
const MAX_VOLUME: u16 = 200;

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Command {
    Account { uuid: Uuid, name: String },
    Connected,
    Disconnected,
    Call { players: Vec<Uuid> },
    Join { group: Uuid },
    Decline { group: Uuid },
    Invite { players: Vec<Uuid> },
    HangUp,
    Muted { muted: bool },
    Deafened { deafened: bool },
    Microphone(Microphone),
    Tuning(Tuning),
    ListDevices,
    MicTest { active: bool },
    ShareStart { group: Uuid },
    ShareStop { group: Uuid },
    ShareWatch { group: Uuid, sharer: Uuid },
    ControlAsk { group: Uuid, sharer: Uuid },
    ControlGrant { group: Uuid, player: Uuid, perms: u16 },
    ControlAccept { group: Uuid, sharer: Uuid },
    ControlDeny { group: Uuid, player: Uuid },
    ControlPerms { group: Uuid, perms: u16 },
    ControlEnd { group: Uuid, sharer: Uuid },
    ControlInput { group: Uuid, sharer: Uuid, input: ControlInput },
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Microphone {
    pub device: Option<String>,
    pub output: Option<String>,
    pub push_to_talk: bool,
    pub pressed: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Tuning {
    pub input_volume: u16,
    pub output_volume: u16,
    pub threshold_db: f32,
    pub noise_suppression: bool,
    pub players: HashMap<Uuid, u16>,
}

impl Tuning {
    fn apply(&self, controls: &AudioControls) {
        controls.set_input_gain(gain(self.input_volume));
        controls.set_output_gain(gain(self.output_volume));
        controls.set_threshold_db(self.threshold_db);
        controls.set_noise_suppression(self.noise_suppression);
    }
}

fn gain(percent: u16) -> f32 {
    f32::from(percent.min(MAX_VOLUME)) / 100.0
}

#[derive(Debug, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Event {
    State { view: Box<VoiceView> },
    Speaking { players: Vec<Uuid> },
    Ended { reason: &'static str },
    Missed { from: Uuid },
    NoAnswer { players: Vec<Uuid> },
    AudioError,
    Devices { inputs: Vec<String>, outputs: Vec<String> },
    MicTest { active: bool },
    Level { db: f32 },
    Log { message: String },
    ShareToken { group: Uuid, sharer: Uuid, role: String, token: String, url: String },
    ShareError { reason: String },
    ControlAsk { group: Uuid, from: Uuid },
    ControlDenied { group: Uuid, sharer: Uuid },
    ControlState { group: Uuid, sharer: Uuid, controller: Option<Uuid>, perms: u16, active: bool },
    ControlInput { from: Uuid, input: ControlInput },
}

fn control_event(event: GameControlEvent) -> Event {
    match event {
        GameControlEvent::Ask { group, from } => Event::ControlAsk { group, from },
        GameControlEvent::Denied { group, sharer } => Event::ControlDenied { group, sharer },
        GameControlEvent::State { group, sharer, controller, perms, active } => Event::ControlState { group, sharer, controller, perms, active },
        GameControlEvent::Input { from, input, .. } => Event::ControlInput { from, input },
    }
}

pub enum Output {
    Frame(Vec<u8>),
    Event(Event),
}

pub enum Input {
    Command(Command),
    Frame(Vec<u8>),
    WatchOver(u64),
    Opened(u64, Session),
    Unreachable(u64),
    Streams(u64, Option<AudioStarted>),
    Session(u64, SessionEvent),
    AudioFailed(u64),
    Devices { inputs: Vec<String>, outputs: Vec<String> },
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub struct Runtime<O: Fn(Output)> {
    output: O,
    inputs: UnboundedSender<Input>,
    name: String,
    machine: CallMachine,
    engine: Arc<Mutex<VoiceEngine>>,
    controls: Arc<AudioControls>,
    mic_test: Arc<Mutex<MicTest>>,
    test_controls: Arc<AudioControls>,
    testing: bool,
    audio: AudioThread,
    session: Option<Arc<Session>>,
    generation: u64,
    streams: u64,
    uses_default_devices: bool,
    audio_connected: bool,
    has_microphone: bool,
    microphone: Microphone,
    members: Vec<Uuid>,
    heard: HashMap<Uuid, Instant>,
    speaking: Vec<Uuid>,
}

impl<O: Fn(Output)> Runtime<O> {
    pub fn new(inputs: UnboundedSender<Input>, output: O) -> Self {
        let engine = VoiceEngine::new();
        let controls = engine.controls();
        let mic_test = MicTest::new();
        let test_controls = mic_test.controls();
        Self {
            output,
            inputs,
            name: String::new(),
            machine: CallMachine::default(),
            engine: Arc::new(Mutex::new(engine)),
            controls,
            mic_test: Arc::new(Mutex::new(mic_test)),
            test_controls,
            testing: false,
            audio: AudioThread::default(),
            session: None,
            generation: 0,
            streams: 0,
            uses_default_devices: false,
            audio_connected: false,
            has_microphone: true,
            microphone: Microphone::default(),
            members: Vec::new(),
            heard: HashMap::new(),
            speaking: Vec::new(),
        }
    }

    pub async fn run(mut self, mut inputs: UnboundedReceiver<Input>) {
        let mut poll = tokio::time::interval(SPEAKING_POLL);
        poll.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            tokio::select! {
                input = inputs.recv() => match input {
                    Some(input) => self.handle(input),
                    None => break,
                },
                _ = poll.tick(), if self.session.is_some() || self.testing => self.poll(),
            }
        }
        self.stop_audio();
    }

    fn handle(&mut self, input: Input) {
        match input {
            Input::Command(command) => self.command(command),
            Input::Frame(body) => match ServerControl::decode(&body) {
                Ok(Some(ServerControl::ShareToken(ShareToken { group, sharer, role, token, url }))) => {
                    self.emit(Event::ShareToken { group, sharer, role, token, url })
                }
                Ok(Some(ServerControl::ShareError { reason, .. })) => self.emit(Event::ShareError { reason }),
                Ok(Some(ServerControl::Game(event))) => self.emit(control_event(event)),
                Ok(Some(message)) => self.step(|m| m.server(message)),
                Ok(None) => {}
                Err(e) => log::warn!("[Voice] Broken voice frame: {e}"),
            },
            Input::WatchOver(id) => self.step(|m| m.watch_over(id)),
            Input::Opened(generation, session) if generation == self.generation => {
                self.session = Some(Arc::new(session));
                self.start_streams();
            }
            Input::Unreachable(generation) if generation == self.generation => {
                self.step(CallMachine::hang_up);
                self.emit(Event::Ended { reason: CallEndReason::NoResponse.as_str() });
            }
            Input::Streams(streams, started) if streams == self.streams => {
                self.has_microphone = started.is_some_and(|s| s.microphone);
                if self.testing && !self.has_microphone {
                    self.set_mic_test(false);
                }
                if started.is_none() {
                    self.emit(Event::AudioError);
                }
                self.emit_state();
            }
            Input::Session(generation, event) if generation == self.generation => self.session_event(event),
            Input::AudioFailed(streams) if streams == self.streams => self.recover_streams(),
            Input::Devices { inputs, outputs } => self.emit(Event::Devices { inputs, outputs }),
            _ => {}
        }
    }

    fn command(&mut self, command: Command) {
        match command {
            Command::Account { uuid, name } => {
                self.name = name;
                self.step(|m| m.switch_account(uuid));
            }
            Command::Connected => self.step(CallMachine::reconnected),
            Command::Disconnected => self.step(CallMachine::disconnected),
            Command::Call { players } => self.step(|m| m.call(players)),
            Command::Join { group } => self.step(|m| m.join(group)),
            Command::Decline { group } => self.step(|m| m.decline(group)),
            Command::Invite { players } => self.step(|m| m.invite(players)),
            Command::HangUp => self.step(CallMachine::hang_up),
            Command::Muted { muted } => self.step(|m| m.set_muted(muted)),
            Command::Deafened { deafened } => self.step(|m| m.set_deafened(deafened)),
            Command::Microphone(microphone) => self.set_microphone(microphone),
            Command::Tuning(tuning) => self.tune(&tuning),
            Command::ListDevices => self.list_devices(),
            Command::MicTest { active } => self.set_mic_test(active),
            Command::ShareStart { group } => self.send(&ClientControl::ShareStart(group)),
            Command::ShareStop { group } => self.send(&ClientControl::ShareStop(group)),
            Command::ShareWatch { group, sharer } => self.send(&ClientControl::ShareWatch { group, sharer }),
            Command::ControlAsk { group, sharer } => self.send(&ClientControl::Game(GameControl::Ask { group, sharer })),
            Command::ControlGrant { group, player, perms } => self.send(&ClientControl::Game(GameControl::Grant { group, player, perms })),
            Command::ControlAccept { group, sharer } => self.send(&ClientControl::Game(GameControl::Accept { group, sharer })),
            Command::ControlDeny { group, player } => self.send(&ClientControl::Game(GameControl::Deny { group, player })),
            Command::ControlPerms { group, perms } => self.send(&ClientControl::Game(GameControl::Perms { group, perms })),
            Command::ControlEnd { group, sharer } => self.send(&ClientControl::Game(GameControl::End { group, sharer })),
            Command::ControlInput { group, sharer, input } => self.send(&ClientControl::Game(GameControl::Input { group, sharer, input })),
        }
    }

    fn tune(&mut self, tuning: &Tuning) {
        tuning.apply(&self.controls);
        tuning.apply(&self.test_controls);
        let mut engine = lock(&self.engine);
        for (player, volume) in &tuning.players {
            engine.set_peer_gain(*player, gain(*volume));
        }
    }

    fn list_devices(&self) {
        let inputs = self.inputs.clone();
        tokio::task::spawn_blocking(move || {
            let names = |devices: Vec<AudioDevice>| devices.into_iter().map(|device| device.name).collect();
            let _ = inputs.send(Input::Devices { inputs: names(input_devices()), outputs: names(output_devices()) });
        });
    }

    fn set_mic_test(&mut self, active: bool) {
        if active == self.testing {
            return;
        }
        self.testing = active;
        if self.session.is_none() {
            if active {
                self.uses_default_devices = false;
                self.start_streams();
            } else {
                self.stop_streams();
            }
        }
        self.emit(Event::MicTest { active });
    }

    fn set_microphone(&mut self, microphone: Microphone) {
        self.controls.set_mode(if microphone.push_to_talk { TransmitMode::PushToTalk } else { TransmitMode::Voice });
        self.controls.set_push_to_talk(microphone.pressed);
        let devices_changed = (&microphone.device, &microphone.output) != (&self.microphone.device, &self.microphone.output);
        self.microphone = microphone;
        if devices_changed {
            self.uses_default_devices = false;
            self.start_streams();
        }
    }

    fn step(&mut self, step: impl FnOnce(&mut CallMachine) -> Vec<CallEffect>) {
        let held_voice = self.machine.link().holds_voice();
        for effect in step(&mut self.machine) {
            self.apply(effect);
        }
        if self.session.is_none() && held_voice != self.machine.link().holds_voice() {
            self.stop_streams();
            self.start_streams();
        }
        let (muted, deafened) = self.machine.status();
        self.controls.set_muted(muted);
        self.controls.set_deafened(deafened);
        self.forget_departed();
        self.emit_state();
    }

    fn apply(&mut self, effect: CallEffect) {
        match effect {
            CallEffect::StartAudio(info) => self.open_session(info),
            CallEffect::StopAudio => {
                self.stop_audio();
                self.set_mic_test(false);
            }
            CallEffect::Watch { id, after } => {
                let inputs = self.inputs.clone();
                tokio::spawn(async move {
                    tokio::time::sleep(after).await;
                    let _ = inputs.send(Input::WatchOver(id));
                });
            }
            CallEffect::Ended(reason) => self.emit(Event::Ended { reason: reason.as_str() }),
            CallEffect::Missed(ring) => self.emit(Event::Missed { from: ring.from }),
            CallEffect::NoAnswer(players) => self.emit(Event::NoAnswer { players }),
            request => {
                if let Some(message) = request.request(&self.name) {
                    self.send(&message);
                }
            }
        }
    }

    fn send(&self, message: &ClientControl<'_>) {
        if let Some(body) = message.encode_valid() {
            (self.output)(Output::Frame(body));
        }
    }

    fn open_session(&mut self, info: SecretInfo) {
        self.stop_audio();
        let (generation, inputs) = (self.generation, self.inputs.clone());
        tokio::spawn(async move {
            let config = SessionConfig::new(info.server_address(), info.player, info.secret);
            let (session, mut events) = match Session::start(config).await {
                Ok(started) => started,
                Err(e) => {
                    log::warn!("[Voice] Could not open the voice session: {e}");
                    let _ = inputs.send(Input::Unreachable(generation));
                    return;
                }
            };
            let _ = inputs.send(Input::Opened(generation, session));
            while let Some(event) = events.recv().await {
                if inputs.send(Input::Session(generation, event)).is_err() {
                    break;
                }
            }
        });
    }

    fn call_streams(&self, session: Arc<Session>) -> (CaptureSink, PlaybackSource) {
        let (capture, playback) = (self.engine.clone(), self.engine.clone());
        let send = move |pcm: &[i16]| {
            let packets = lock(&capture).capture(pcm);
            packets.into_iter().for_each(|packet| session.send_mic(packet, false));
        };
        (Box::new(send), Box::new(move |out| lock(&playback).render(out)))
    }

    fn test_streams(&self) -> (CaptureSink, PlaybackSource) {
        let (capture, playback) = (self.mic_test.clone(), self.mic_test.clone());
        (Box::new(move |pcm| lock(&capture).capture(pcm)), Box::new(move |out| lock(&playback).render(out)))
    }

    fn start_streams(&mut self) {
        let (capture, playback) = match self.session.clone() {
            Some(session) => self.call_streams(session),
            None if self.testing && !self.machine.link().holds_voice() => self.test_streams(),
            None => return,
        };
        self.streams += 1;
        let (streams, inputs, failed) = (self.streams, self.inputs.clone(), self.inputs.clone());
        let on_failure = Arc::new(move || {
            let _ = failed.send(Input::AudioFailed(streams));
        });
        let (input, output) = if self.uses_default_devices { (None, None) } else { (self.microphone.device.clone(), self.microphone.output.clone()) };
        let started = self.audio.start(StreamRequest { input, output, capture, playback, on_failure });
        tokio::spawn(async move {
            let started = started.await.inspect_err(|e| log::warn!("[Voice] Could not start audio devices: {e}")).ok();
            let _ = inputs.send(Input::Streams(streams, started));
        });
    }

    fn recover_streams(&mut self) {
        if !self.uses_default_devices {
            self.uses_default_devices = true;
            return self.start_streams();
        }
        if self.session.is_none() {
            return self.set_mic_test(false);
        }
        self.stop_streams();
        self.has_microphone = false;
        self.emit(Event::AudioError);
        self.emit_state();
    }

    fn stop_streams(&mut self) {
        self.audio.stop();
        self.streams += 1;
    }

    fn stop_audio(&mut self) {
        if let Some(session) = self.session.take() {
            session.close();
        }
        self.stop_streams();
        self.generation += 1;
        self.uses_default_devices = false;
        self.audio_connected = false;
        self.has_microphone = true;
        self.heard.clear();
        self.set_speaking(Vec::new());
    }

    fn session_event(&mut self, event: SessionEvent) {
        match event {
            SessionEvent::Audio(audio) => self.hear(audio),
            SessionEvent::Connected => self.set_audio_connected(true),
            SessionEvent::Reconnecting => self.set_audio_connected(false),
        }
    }

    fn hear(&mut self, audio: IncomingAudio) {
        if self.controls.is_deafened() || !self.members.contains(&audio.sender) {
            return;
        }
        self.heard.insert(audio.sender, Instant::now());
        lock(&self.engine).receive(audio.sender, audio.seq, audio.data);
    }

    fn set_audio_connected(&mut self, connected: bool) {
        self.audio_connected = connected;
        self.emit_state();
    }

    fn forget_departed(&mut self) {
        let me = self.machine.me();
        self.members = self.machine.current_call().map(|call| call.members.iter().map(|m| m.player).filter(|p| *p != me).collect()).unwrap_or_default();
        let mut engine = lock(&self.engine);
        for speaker in engine.speakers() {
            if !self.members.contains(&speaker) {
                engine.remove_speaker(speaker);
            }
        }
        self.heard.retain(|player, _| self.members.contains(player));
    }

    fn poll(&mut self) {
        if self.session.is_some() {
            self.update_speaking();
        }
        if self.testing {
            let controls = if self.session.is_some() { &self.controls } else { &self.test_controls };
            self.emit(Event::Level { db: controls.level_db() });
        }
    }

    fn update_speaking(&mut self) {
        let mut speaking: Vec<Uuid> = self.heard.iter().filter(|(_, at)| at.elapsed() < SPEAKING_HOLD).map(|(player, _)| *player).collect();
        if self.has_microphone && self.controls.is_transmitting() {
            speaking.push(self.machine.me());
        }
        speaking.sort();
        self.set_speaking(speaking);
    }

    fn set_speaking(&mut self, speaking: Vec<Uuid>) {
        if speaking != self.speaking {
            self.speaking = speaking.clone();
            self.emit(Event::Speaking { players: speaking });
        }
    }

    fn emit_state(&self) {
        let view = VoiceView { audio_connected: self.audio_connected, microphone: self.has_microphone, ..VoiceView::of(&self.machine) };
        self.emit(Event::State { view: Box::new(view) });
    }

    fn emit(&self, event: Event) {
        (self.output)(Output::Event(event));
    }
}

pub fn start(output: impl Fn(Output) + Send + 'static) -> std::io::Result<UnboundedSender<Input>> {
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
    let (inputs, received) = mpsc::unbounded_channel();
    let host = Runtime::new(inputs.clone(), output);
    std::thread::Builder::new().name("nrc-call".into()).spawn(move || runtime.block_on(host.run(received)))?;
    Ok(inputs)
}
