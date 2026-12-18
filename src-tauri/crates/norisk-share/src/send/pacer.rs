use std::time::Duration;

const REPEAT_AFTER: Duration = Duration::from_secs(1);
const KEYFRAME_GAP: Duration = Duration::from_millis(500);

pub(super) struct Pacer {
    interval: Duration,
    due: Duration,
    sent: Option<(u64, Duration)>,
    keyframe: Option<Duration>,
}

impl Pacer {
    pub(super) fn new(fps: u32) -> Self {
        Self { interval: Duration::from_secs(1) / fps, due: Duration::ZERO, sent: None, keyframe: None }
    }

    pub(super) fn wants(&self, now: Duration, frame: u64, keyframe: bool) -> bool {
        let Some((sent, at)) = self.sent else { return true };
        now >= self.due && (frame != sent || keyframe || now >= at + REPEAT_AFTER)
    }

    pub(super) fn allows_keyframe(&self, now: Duration) -> bool {
        self.keyframe.is_none_or(|last| now >= last + KEYFRAME_GAP)
    }

    pub(super) fn sent(&mut self, now: Duration, frame: u64, keyframe: bool) {
        let on_schedule = self.sent.is_some() && now <= self.due + self.interval;
        self.due = if on_schedule { self.due } else { now } + self.interval;
        self.sent = Some((frame, now));
        if keyframe {
            self.keyframe = Some(now);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECONDS: u64 = 20;

    fn shown_on_refresh(source_fps: f64, refresh: f64) -> Vec<Duration> {
        let frames = (source_fps * SECONDS as f64) as u64;
        let mut ticks: Vec<u64> = (0..frames).map(|frame| (frame as f64 / source_fps * refresh - 1e-6).ceil() as u64).collect();
        ticks.dedup();
        ticks.into_iter().map(|tick| Duration::from_secs_f64(tick as f64 / refresh)).collect()
    }

    fn sent_times(arrivals: &[Duration], fps: u32) -> Vec<Duration> {
        let mut pacer = Pacer::new(fps);
        let mut sent = Vec::new();
        for now in (0..SECONDS * 1000).map(Duration::from_millis) {
            let newest = arrivals.partition_point(|arrival| *arrival <= now) as u64;
            if newest > 0 && pacer.wants(now, newest, false) {
                pacer.sent(now, newest, false);
                sent.push(now);
            }
        }
        sent
    }

    fn rate(sent: &[Duration]) -> f64 {
        sent.len() as f64 / SECONDS as f64
    }

    #[test]
    fn sources_at_or_above_the_target_reach_it_on_every_refresh_rate() {
        for refresh in [60.0, 75.0, 120.0, 144.0, 165.0, 240.0] {
            for target in [30, 60] {
                for source in [target as f64, 60.0, refresh] {
                    let rate = rate(&sent_times(&shown_on_refresh(source, refresh), target));
                    assert!((rate - target as f64).abs() < 0.5, "{source} fps on {refresh} Hz sent {rate} instead of {target}");
                }
            }
        }
    }

    #[test]
    fn a_fast_source_is_sent_in_even_steps() {
        for target in [30, 60] {
            let sent = sent_times(&shown_on_refresh(144.0, 144.0), target);
            let widest = sent.windows(2).map(|pair| pair[1] - pair[0]).max().unwrap();
            assert!(widest <= Duration::from_secs(1) / target + Duration::from_millis(2), "{target} fps had a gap of {widest:?}");
        }
    }

    #[test]
    fn a_slow_source_keeps_its_own_rate() {
        assert!((rate(&sent_times(&shown_on_refresh(24.0, 144.0), 30)) - 24.0).abs() < 0.5);
    }

    #[test]
    fn a_pause_is_not_followed_by_a_burst() {
        let mut pacer = Pacer::new(30);
        pacer.sent(Duration::ZERO, 1, false);
        let resumed = Duration::from_secs(5);
        pacer.sent(resumed, 2, false);
        assert!(!pacer.wants(resumed + Duration::from_millis(30), 3, true));
        assert!(pacer.wants(resumed + Duration::from_millis(34), 3, false));
    }

    #[test]
    fn a_static_picture_is_sent_again_for_a_keyframe_and_once_a_second() {
        let mut pacer = Pacer::new(30);
        pacer.sent(Duration::ZERO, 1, false);
        for millis in (40..1000).step_by(40) {
            assert!(!pacer.wants(Duration::from_millis(millis), 1, false), "nothing new after {millis} ms");
        }
        assert!(pacer.wants(Duration::from_millis(400), 1, true), "a late watcher gets the old picture");
        assert!(pacer.wants(Duration::from_secs(1), 1, false));
    }

    #[test]
    fn a_new_quality_starts_with_the_picture_already_there() {
        let mut pacer = Pacer::new(30);
        pacer.sent(Duration::from_secs(3), 1, false);
        assert!(!pacer.wants(Duration::from_secs(3), 1, false));
        assert!(Pacer::new(30).wants(Duration::from_secs(3), 1, false));
    }

    #[test]
    fn a_layer_switched_on_and_off_all_the_time_gets_two_keyframes_a_second() {
        let mut pacer = Pacer::new(30);
        let mut keyframes = 0;
        for now in (0..2000).map(Duration::from_millis) {
            let keyframe = pacer.allows_keyframe(now);
            if pacer.wants(now, 1, keyframe) {
                pacer.sent(now, 1, keyframe);
                keyframes += keyframe as u32;
            }
        }
        assert_eq!(keyframes, 4);
    }
}
