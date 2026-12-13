use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use norisk_voice::audio::{AudioControls, AudioStarted, CaptureSink, PlaybackSource, TransmitMode, VoiceEngine};
use norisk_voice::audio_thread::{AudioThread, StreamRequest};
use norisk_voice::call::{CallEffect, CallMachine};
use norisk_voice::control::{SecretInfo, ServerControl};
use norisk_voice::session::{IncomingAudio, Session, SessionConfig, SessionEvent};
use norisk_voice::view::VoiceView;
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};
use tokio::time::Instant;
use uuid::Uuid;

const SPEAKING_POLL: Duration = Duration::from_millis(100);
const SPEAKING_HOLD: Duration = Duration::from_millis(300);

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
    Volume { percent: u16 },
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Microphone {
    pub device: Option<String>,
    pub output: Option<String>,
    pub push_to_talk: bool,
    pub pressed: bool,
}

#[derive(Debug, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Event {
    State { view: Box<VoiceView> },
    Speaking { players: Vec<Uuid> },
    Ended { reason: &'static str },
    AudioError,
    Log { message: String },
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
    Streams(u64, Option<AudioStarted>),
    Session(u64, SessionEvent),
    AudioFailed(u64),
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
    audio: AudioThread,
    session: Option<Arc<Session>>,
    generation: u64,
    recovered: u64,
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
        Self {
            output,
            inputs,
            name: String::new(),
            machine: CallMachine::default(),
            engine: Arc::new(Mutex::new(engine)),
            controls,
            audio: AudioThread::default(),
            session: None,
            generation: 0,
            recovered: 0,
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
                _ = poll.tick(), if self.session.is_some() => self.update_speaking(),
            }
        }
        self.stop_audio();
    }

    fn handle(&mut self, input: Input) {
        match input {
            Input::Command(command) => self.command(command),
            Input::Frame(body) => match ServerControl::decode(&body) {
                Ok(Some(message)) => self.step(|m| m.server(message)),
                Ok(None) => {}
                Err(e) => log::warn!("[Voice] Broken voice frame: {e}"),
            },
            Input::WatchOver(id) => self.step(|m| m.watch_over(id)),
            Input::Opened(generation, session) if generation == self.generation => {
                self.session = Some(Arc::new(session));
                self.start_streams();
            }
            Input::Streams(generation, started) if generation == self.generation => {
                self.has_microphone = started.is_some_and(|s| s.microphone);
                if started.is_none() {
                    self.emit(Event::AudioError);
                }
                self.emit_state();
            }
            Input::Session(generation, event) if generation == self.generation => self.session_event(event),
            Input::AudioFailed(generation) if generation == self.generation && self.recovered != generation => {
                self.recovered = generation;
                self.microphone.device = None;
                self.microphone.output = None;
                self.start_streams();
            }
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
            Command::Volume { percent } => self.controls.set_output_gain(f32::from(percent.min(200)) / 100.0),
        }
    }

    fn set_microphone(&mut self, microphone: Microphone) {
        self.controls.set_mode(if microphone.push_to_talk { TransmitMode::PushToTalk } else { TransmitMode::Voice });
        self.controls.set_push_to_talk(microphone.pressed);
        let devices_changed = (&microphone.device, &microphone.output) != (&self.microphone.device, &self.microphone.output);
        self.microphone = microphone;
        if devices_changed && self.session.is_some() {
            self.start_streams();
        }
    }

    fn step(&mut self, step: impl FnOnce(&mut CallMachine) -> Vec<CallEffect>) {
        for effect in step(&mut self.machine) {
            self.apply(effect);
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
            CallEffect::StopAudio => self.stop_audio(),
            CallEffect::Watch { id, after } => {
                let inputs = self.inputs.clone();
                tokio::spawn(async move {
                    tokio::time::sleep(after).await;
                    let _ = inputs.send(Input::WatchOver(id));
                });
            }
            CallEffect::Ended(reason) => self.emit(Event::Ended { reason: reason.as_str() }),
            request => {
                if let Some(body) = request.request(&self.name).and_then(|message| message.encode_valid()) {
                    (self.output)(Output::Frame(body));
                }
            }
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
                    let _ = inputs.send(Input::Streams(generation, None));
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

    fn start_streams(&mut self) {
        let Some(session) = self.session.clone() else { return };
        let (capture_engine, playback_engine) = (self.engine.clone(), self.engine.clone());
        let capture: CaptureSink = Box::new(move |pcm| {
            let packets = lock(&capture_engine).capture(pcm);
            packets.into_iter().for_each(|packet| session.send_mic(packet, false));
        });
        let playback: PlaybackSource = Box::new(move |out| lock(&playback_engine).render(out));
        let (generation, inputs, failed) = (self.generation, self.inputs.clone(), self.inputs.clone());
        let on_failure = Arc::new(move || {
            let _ = failed.send(Input::AudioFailed(generation));
        });
        let (input, output) = (self.microphone.device.clone(), self.microphone.output.clone());
        let started = self.audio.start(StreamRequest { input, output, capture, playback, on_failure });
        tokio::spawn(async move {
            let started = started.await.inspect_err(|e| log::warn!("[Voice] Could not start audio devices: {e}")).ok();
            let _ = inputs.send(Input::Streams(generation, started));
        });
    }

    fn stop_audio(&mut self) {
        if let Some(session) = self.session.take() {
            session.close();
        }
        self.audio.stop();
        self.generation += 1;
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

    fn update_speaking(&mut self) {
        let mut speaking: Vec<Uuid> = self.heard.iter().filter(|(_, at)| at.elapsed() < SPEAKING_HOLD).map(|(player, _)| *player).collect();
        if self.controls.is_transmitting() {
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
