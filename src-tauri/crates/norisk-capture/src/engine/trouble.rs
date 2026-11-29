use std::collections::VecDeque;
use std::time::{Duration, Instant};

use super::target::Aim;

pub const TROUBLE_WINDOW: Duration = Duration::from_secs(120);
pub const TROUBLE_LIMIT: usize = 3;
pub const FIRST_REST: Duration = Duration::from_secs(60);

#[derive(Debug, PartialEq, Eq)]
pub enum Verdict {
    Report,
    Quiet,
    Rest(Duration),
}

#[derive(Default)]
pub struct Trouble {
    aim: Option<Aim>,
    recent: VecDeque<Instant>,
    rests: u32,
    resting_until: Option<Instant>,
}

impl Trouble {
    pub fn note(&mut self, aim: &Aim, now: Instant) -> Verdict {
        if self.aim.as_ref() != Some(aim) {
            *self = Trouble {
                aim: Some(aim.clone()),
                ..Default::default()
            };
        }
        self.recent.retain(|at| now.saturating_duration_since(*at) < TROUBLE_WINDOW);
        self.recent.push_back(now);

        if self.recent.len() >= TROUBLE_LIMIT {
            let rest = FIRST_REST * 2u32.pow(self.rests.min(3));
            self.rests += 1;
            self.recent.clear();
            self.resting_until = Some(now + rest);
            return Verdict::Rest(rest);
        }
        if self.recent.len() == 1 {
            Verdict::Report
        } else {
            Verdict::Quiet
        }
    }

    pub fn rest_ends(&self, aim: &Aim, now: Instant) -> Option<Instant> {
        self.resting_until
            .filter(|until| self.aim.as_ref() == Some(aim) && now < *until)
    }

    pub fn resting_at_all(&self, now: Instant) -> bool {
        self.resting_until.is_some_and(|until| now < until)
    }

    pub fn retry_in(&self, now: Instant) -> Option<u32> {
        self.resting_until
            .filter(|until| now < *until)
            .map(|until| until.saturating_duration_since(now).as_secs_f64().ceil() as u32)
    }

    pub fn has_history(&self) -> bool {
        self.rests + self.recent.len() as u32 > 0
    }
}
