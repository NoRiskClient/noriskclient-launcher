use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;
use std::time::{Duration, Instant};

use anyhow::{anyhow, bail, Result};
use libpulse_binding::callbacks::ListResult;
use libpulse_binding::context::{Context, FlagSet as ContextFlags, State as ContextState};
use libpulse_binding::def::BufferAttr;
use libpulse_binding::mainloop::standard::{IterateResult, Mainloop};
use libpulse_binding::proplist::properties;
use libpulse_binding::sample::{Format, Spec};
use libpulse_binding::stream::{FlagSet as StreamFlags, PeekResult, State as StreamState, Stream};

use crate::audio::encoder::{OUTPUT_CHANNELS, OUTPUT_SAMPLE_RATE};

const REFRESH_EVERY: Duration = Duration::from_millis(500);
const LATENCY: Duration = Duration::from_millis(60);
const PREBUFFER_MS: usize = 40;
const MAX_QUEUED_MS: usize = 250;
const BEHIND_LIMIT: Duration = Duration::from_millis(250);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Apps {
    Only(u32),
    AllBut(u32),
    AllButExecutable(String),
}

#[derive(Clone, Default)]
struct Client {
    pid: Option<u32>,
    binary: Option<String>,
}

impl Client {
    fn from(proplist: &libpulse_binding::proplist::Proplist) -> Self {
        Self {
            pid: proplist.get_str(properties::APPLICATION_PROCESS_ID).and_then(|pid| pid.parse().ok()),
            binary: proplist.get_str(properties::APPLICATION_PROCESS_BINARY),
        }
    }

    fn or(self, fallback: Option<&Client>) -> Self {
        let fallback = fallback.cloned().unwrap_or_default();
        Self { pid: self.pid.or(fallback.pid), binary: self.binary.or(fallback.binary) }
    }
}

fn parent_of(pid: u32) -> Option<u32> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    stat.rsplit_once(')')?.1.split_whitespace().nth(1)?.parse().ok()
}

fn lineage(pid: u32) -> Vec<u32> {
    let mut chain = vec![pid];
    let mut current = pid;
    while let Some(parent) = parent_of(current).filter(|parent| *parent > 1 && !chain.contains(parent)) {
        chain.push(parent);
        current = parent;
    }
    chain
}

fn executable_name(pid: u32) -> Option<String> {
    std::fs::read_link(format!("/proc/{pid}/exe"))
        .ok()
        .and_then(|path| path.file_name().map(|name| name.to_string_lossy().into_owned()))
}

fn same_program(name: &str, wanted: &str) -> bool {
    let strip = |value: &str| {
        let value = value.trim().to_ascii_lowercase();
        value.strip_suffix(".exe").map(str::to_string).unwrap_or(value)
    };
    strip(name) == strip(wanted)
}

impl Apps {
    fn wants(&self, client: &Client) -> bool {
        let chain = client.pid.map(lineage).unwrap_or_default();
        match self {
            Apps::Only(pid) => chain.contains(pid),
            Apps::AllBut(pid) => !chain.contains(pid),
            Apps::AllButExecutable(executable) => {
                let by_binary = client.binary.as_deref().is_some_and(|binary| same_program(binary, executable));
                let by_process = chain
                    .iter()
                    .filter_map(|pid| executable_name(*pid))
                    .any(|name| same_program(&name, executable));
                !(by_binary || by_process)
            }
        }
    }
}

#[derive(Default)]
struct Snapshot {
    monitors: HashMap<u32, String>,
    clients: HashMap<u32, Client>,
    inputs: Vec<(u32, u32, Client, Option<u32>)>,
    sinks_done: bool,
    clients_done: bool,
    inputs_done: bool,
}

struct Tap {
    stream: Stream,
    queue: VecDeque<f32>,
    primed: bool,
}

pub struct AppAudio {
    apps: Apps,
    mainloop: Mainloop,
    context: Context,
    taps: HashMap<u32, Tap>,
    snapshot: Option<Rc<RefCell<Snapshot>>>,
    next_refresh: Instant,
    next_tick: Instant,
    origin: Instant,
    chunk: Duration,
}

fn samples_for(ms: usize) -> usize {
    OUTPUT_SAMPLE_RATE as usize * ms / 1_000 * OUTPUT_CHANNELS as usize
}

impl AppAudio {
    pub fn connect(apps: Apps, origin: Instant, chunk: Duration) -> Result<Self> {
        let mut mainloop = Mainloop::new().ok_or_else(|| anyhow!("could not create a sound server loop"))?;
        let mut context =
            Context::new(&mainloop, "NoRisk Clips").ok_or_else(|| anyhow!("could not talk to the sound server"))?;
        context.connect(None, ContextFlags::NOAUTOSPAWN, None)?;
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            match mainloop.iterate(false) {
                IterateResult::Success(_) => {}
                IterateResult::Quit(_) | IterateResult::Err(_) => bail!("the sound server loop failed"),
            }
            match context.get_state() {
                ContextState::Ready => break,
                ContextState::Failed | ContextState::Terminated => bail!("the sound server refused the connection"),
                _ if Instant::now() > deadline => bail!("the sound server did not answer"),
                _ => std::thread::sleep(Duration::from_millis(2)),
            }
        }
        let now = Instant::now();
        Ok(Self {
            apps,
            mainloop,
            context,
            taps: HashMap::new(),
            snapshot: None,
            next_refresh: now,
            next_tick: now + chunk,
            origin,
            chunk,
        })
    }

    pub fn next(&mut self, chunk: &mut [f32]) -> Result<i64> {
        loop {
            self.service()?;
            let now = Instant::now();
            if now >= self.next_tick {
                if now.saturating_duration_since(self.next_tick) > BEHIND_LIMIT {
                    log::debug!("Program audio fell behind; skipping ahead");
                    self.next_tick = now;
                }
                break;
            }
            std::thread::sleep(self.next_tick.saturating_duration_since(now).min(Duration::from_millis(2)));
        }
        chunk.fill(0.0);
        for tap in self.taps.values_mut() {
            if !tap.primed {
                if tap.queue.len() < samples_for(PREBUFFER_MS) {
                    continue;
                }
                tap.primed = true;
            }
            let take = chunk.len().min(tap.queue.len());
            for (slot, sample) in chunk.iter_mut().zip(tap.queue.drain(..take)) {
                *slot += sample;
            }
            if tap.queue.is_empty() {
                tap.primed = false;
            }
        }
        let stamp = self.next_tick.saturating_duration_since(self.origin).saturating_sub(LATENCY);
        self.next_tick += self.chunk;
        Ok(stamp.as_nanos() as i64 / 100)
    }

    fn service(&mut self) -> Result<()> {
        match self.mainloop.iterate(false) {
            IterateResult::Success(_) => {}
            IterateResult::Quit(_) | IterateResult::Err(_) => bail!("the sound server loop failed"),
        }
        if !matches!(self.context.get_state(), ContextState::Ready) {
            bail!("lost the connection to the sound server");
        }
        let limit = samples_for(MAX_QUEUED_MS);
        let keep = samples_for(PREBUFFER_MS + 20);
        for tap in self.taps.values_mut() {
            loop {
                match tap.stream.peek() {
                    Ok(PeekResult::Empty) | Err(_) => break,
                    Ok(PeekResult::Hole(_)) => {}
                    Ok(PeekResult::Data(bytes)) => tap.queue.extend(
                        bytes.chunks_exact(4).map(|b| f32::from_ne_bytes([b[0], b[1], b[2], b[3]])),
                    ),
                }
                let _ = tap.stream.discard();
            }
            if tap.queue.len() > limit {
                let excess = tap.queue.len() - keep;
                tap.queue.drain(..excess - excess % OUTPUT_CHANNELS as usize);
            }
        }
        self.refresh();
        Ok(())
    }

    fn refresh(&mut self) {
        if let Some(snapshot) = self.snapshot.clone() {
            let ready = {
                let snapshot = snapshot.borrow();
                snapshot.sinks_done && snapshot.clients_done && snapshot.inputs_done
            };
            if ready {
                self.snapshot = None;
                self.apply(&snapshot.take());
            }
            return;
        }
        if Instant::now() < self.next_refresh {
            return;
        }
        self.next_refresh = Instant::now() + REFRESH_EVERY;
        let snapshot = Rc::new(RefCell::new(Snapshot::default()));
        let introspect = self.context.introspect();
        {
            let snapshot = snapshot.clone();
            introspect.get_sink_info_list(move |result| {
                let mut snapshot = snapshot.borrow_mut();
                match result {
                    ListResult::Item(sink) => {
                        if let Some(monitor) = sink.monitor_source_name.as_ref() {
                            snapshot.monitors.insert(sink.index, monitor.to_string());
                        }
                    }
                    ListResult::End | ListResult::Error => snapshot.sinks_done = true,
                }
            });
        }
        {
            let snapshot = snapshot.clone();
            introspect.get_client_info_list(move |result| {
                let mut snapshot = snapshot.borrow_mut();
                match result {
                    ListResult::Item(client) => {
                        snapshot.clients.insert(client.index, Client::from(&client.proplist));
                    }
                    ListResult::End | ListResult::Error => snapshot.clients_done = true,
                }
            });
        }
        {
            let snapshot = snapshot.clone();
            introspect.get_sink_input_info_list(move |result| {
                let mut snapshot = snapshot.borrow_mut();
                match result {
                    ListResult::Item(input) => {
                        snapshot.inputs.push((input.index, input.sink, Client::from(&input.proplist), input.client));
                    }
                    ListResult::End | ListResult::Error => snapshot.inputs_done = true,
                }
            });
        }
        self.snapshot = Some(snapshot);
    }

    fn apply(&mut self, snapshot: &Snapshot) {
        let wanted: HashMap<u32, &str> = snapshot
            .inputs
            .iter()
            .filter(|(_, _, client, owner)| {
                self.apps.wants(&client.clone().or(owner.and_then(|owner| snapshot.clients.get(&owner))))
            })
            .filter_map(|(index, sink, _, _)| snapshot.monitors.get(sink).map(|monitor| (*index, monitor.as_str())))
            .collect();
        self.taps.retain(|index, tap| {
            let alive = matches!(tap.stream.get_state(), StreamState::Creating | StreamState::Ready);
            let keep = alive && wanted.contains_key(index);
            if !keep {
                log::debug!("Stopped listening to program audio stream {index}");
                let _ = tap.stream.disconnect();
            }
            keep
        });
        for (index, monitor) in wanted {
            if self.taps.contains_key(&index) {
                continue;
            }
            match self.listen(index, monitor) {
                Ok(stream) => {
                    log::info!("Listening to program audio stream {index}");
                    self.taps.insert(index, Tap { stream, queue: VecDeque::new(), primed: false });
                }
                Err(error) => log::warn!("Could not listen to program audio stream {index}: {error:#}"),
            }
        }
    }

    fn listen(&mut self, index: u32, monitor: &str) -> Result<Stream> {
        let spec = Spec { format: Format::F32le, rate: OUTPUT_SAMPLE_RATE as u32, channels: OUTPUT_CHANNELS as u8 };
        let mut stream = Stream::new(&mut self.context, "Program audio", &spec, None)
            .ok_or_else(|| anyhow!("the sound server refused a new stream"))?;
        stream.set_monitor_stream(index)?;
        let fragment = (samples_for(self.chunk.as_millis() as usize) * std::mem::size_of::<f32>()) as u32;
        let attr = BufferAttr { maxlength: u32::MAX, tlength: u32::MAX, prebuf: u32::MAX, minreq: u32::MAX, fragsize: fragment };
        stream.connect_record(Some(monitor), Some(&attr), StreamFlags::ADJUST_LATENCY)?;
        Ok(stream)
    }
}

impl Drop for AppAudio {
    fn drop(&mut self) {
        for tap in self.taps.values_mut() {
            let _ = tap.stream.disconnect();
        }
        self.context.disconnect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_process_ancestry() {
        let me = std::process::id();
        let client = Client { pid: Some(me), binary: None };
        let parent = parent_of(me).expect("parent");
        assert!(Apps::Only(me).wants(&client));
        assert!(Apps::Only(parent).wants(&client) || parent <= 1);
        assert!(!Apps::AllBut(me).wants(&client));
        assert!(Apps::AllBut(u32::MAX).wants(&client));
        let own = executable_name(me).expect("own executable");
        assert!(!Apps::AllButExecutable(own.to_uppercase()).wants(&client));
        assert!(Apps::AllButExecutable("Discord.exe".into()).wants(&client));
    }

    #[test]
    fn falls_back_to_the_owning_client() {
        let stream = Client { pid: None, binary: None };
        let owner = Client { pid: Some(42), binary: Some("java".into()) };
        let merged = stream.or(Some(&owner));
        assert_eq!(merged.pid, Some(42));
        assert_eq!(merged.binary.as_deref(), Some("java"));
        let own = Client { pid: Some(7), binary: None }.or(Some(&owner));
        assert_eq!(own.pid, Some(7));
    }

    #[test]
    fn matches_binaries_case_and_exe_insensitively() {
        let client = Client { pid: None, binary: Some("Discord".into()) };
        assert!(!Apps::AllButExecutable("discord.exe".into()).wants(&client));
        assert!(!Apps::Only(1).wants(&client));
        assert!(Apps::AllBut(1).wants(&client));
    }

    #[test]
    #[ignore = "needs a running sound server playing something"]
    fn hears_programs_other_than_itself() {
        let mut audio = AppAudio::connect(Apps::AllBut(std::process::id()), Instant::now(), Duration::from_millis(20))
            .expect("connected");
        let mut chunk = vec![0f32; samples_for(20)];
        let mut loudest = 0f32;
        let started = Instant::now();
        while started.elapsed() < Duration::from_secs(3) {
            audio.next(&mut chunk).expect("chunk");
            loudest = chunk.iter().fold(loudest, |peak, sample| peak.max(sample.abs()));
        }
        println!("listening to {} streams, loudest sample {loudest}", audio.taps.len());
        assert!(!audio.taps.is_empty());
    }
}
