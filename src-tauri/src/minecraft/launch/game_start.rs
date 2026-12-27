use crate::minecraft::launch::launch_summary::format_duration;
use std::time::{Duration, Instant};

const GIVE_UP_AFTER: Duration = Duration::from_secs(15 * 60);
const LONGEST_MARKER: usize = 32;
const STAGES: [(&str, &[&str]); 3] = [
    ("mod loader is up", &["SpongePowered MIXIN Subsystem"]),
    ("opening its window", &["Backend library:", "LWJGL Version"]),
    ("sound is ready", &["Sound engine started"]),
];

pub struct GameStart {
    pid: u32,
    started: Instant,
    talked: bool,
    open_stages: &'static [(&'static str, &'static [&'static str])],
    last_output: Vec<u8>,
}

impl GameStart {
    pub fn new(pid: u32, started: Instant) -> Self {
        Self { pid, started, talked: false, open_stages: &STAGES, last_output: Vec::new() }
    }

    pub fn is_done(&self) -> bool {
        self.open_stages.is_empty() || self.started.elapsed() > GIVE_UP_AFTER
    }

    pub fn read(&mut self, output: &[u8]) -> Vec<&'static str> {
        let mut reached = Vec::new();
        if !self.talked {
            self.talked = true;
            reached.push("first output");
        }
        self.last_output.extend_from_slice(output);
        let text = String::from_utf8_lossy(&self.last_output);
        while let Some(index) = self
            .open_stages
            .iter()
            .position(|(_, markers)| markers.iter().any(|marker| text.contains(marker)))
        {
            reached.push(self.open_stages[index].0);
            self.open_stages = &self.open_stages[index + 1..];
        }
        let seen = self.last_output.len().saturating_sub(LONGEST_MARKER);
        self.last_output.drain(..seen);
        let elapsed = format_duration(self.started.elapsed().as_millis());
        for stage in &reached {
            log::info!("[Launch] game {}: {} after {}", self.pid, stage, elapsed);
        }
        reached
    }
}
