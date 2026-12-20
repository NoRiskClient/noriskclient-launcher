use std::time::Duration;

const REPEAT_AFTER: Duration = Duration::from_secs(1);
const KEYFRAME_GAP: Duration = Duration::from_millis(500);

pub struct Pacer {
    interval: Duration,
    due: Duration,
    sent: Option<(u64, Duration)>,
    keyframe: Option<Duration>,
}

impl Pacer {
    pub fn new(fps: u32) -> Self {
        Self { interval: Duration::from_secs(1) / fps, due: Duration::ZERO, sent: None, keyframe: None }
    }

    pub fn wants(&self, now: Duration, frame: u64, keyframe: bool) -> bool {
        let Some((sent, at)) = self.sent else { return true };
        now >= self.due && (frame != sent || keyframe || now >= at + REPEAT_AFTER)
    }

    pub fn allows_keyframe(&self, now: Duration) -> bool {
        self.keyframe.is_none_or(|last| now >= last + KEYFRAME_GAP)
    }

    pub fn sent(&mut self, now: Duration, frame: u64, keyframe: bool) {
        let on_schedule = self.sent.is_some() && now <= self.due + self.interval;
        self.due = if on_schedule { self.due } else { now } + self.interval;
        self.sent = Some((frame, now));
        if keyframe {
            self.keyframe = Some(now);
        }
    }
}
