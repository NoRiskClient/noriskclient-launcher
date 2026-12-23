use std::fmt::Write;
use std::time::{Duration, Instant};

use str0m::Event;

const REPORT_EVERY: Duration = Duration::from_secs(10);

pub(crate) struct Tally {
    name: &'static str,
    counts: Vec<(&'static str, u64)>,
    link: String,
    reported: Instant,
}

impl Tally {
    pub(crate) fn new(name: &'static str) -> Self {
        Self { name, counts: Vec::new(), link: String::new(), reported: Instant::now() }
    }

    pub(crate) fn add(&mut self, counter: &'static str, amount: u64) {
        match self.counts.iter_mut().find(|(name, _)| *name == counter) {
            Some((_, count)) => *count += amount,
            None => self.counts.push((counter, amount)),
        }
    }

    pub(crate) fn max(&mut self, counter: &'static str, value: u64) {
        match self.counts.iter_mut().find(|(name, _)| *name == counter) {
            Some((_, count)) => *count = (*count).max(value),
            None => self.counts.push((counter, value)),
        }
    }

    pub(crate) fn link_stats(&mut self, event: &Event) {
        self.link = match event {
            Event::MediaEgressStats(s) => format!("packets={} nacks_in={} plis_in={} remote_loss={:?} rtt={:?}", s.packets, s.nacks, s.plis, s.loss, s.rtt),
            Event::MediaIngressStats(s) => format!("packets={} nacks_out={} plis_out={} loss={:?} jitter={}", s.packets, s.nacks, s.plis, s.loss, s.jitter),
            _ => return,
        };
    }

    pub(crate) fn report_now(&mut self) {
        let mut line = String::new();
        for (name, count) in &self.counts {
            let _ = write!(line, "{name}={count} ");
        }
        log::info!("{} stats: {line}{}", self.name, self.link);
        self.reported = Instant::now();
    }

    pub(crate) fn report_sometimes(&mut self) {
        if self.reported.elapsed() >= REPORT_EVERY {
            self.report_now();
        }
    }
}
