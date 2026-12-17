use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use str0m::media::{Direction, KeyframeRequestKind, MediaData, Mid};
use str0m::{Event, Rtc};

use crate::decode::Decoder;
use crate::frame::LatestFrame;
use crate::rtc::{Connection, Peer, Signal};
use crate::stats::Tally;

const IDLE_WAKE: Duration = Duration::from_millis(100);
const KEYFRAME_THROTTLE: Duration = Duration::from_millis(500);

pub struct Watch {
    stop: Arc<AtomicBool>,
    frames: Arc<LatestFrame>,
    thread: Option<JoinHandle<()>>,
}

impl Watch {
    pub fn start(http_base: &str, room: &str, token: &str, decoder: Box<dyn Decoder>) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let frames = Arc::new(LatestFrame::default());
        let signal = Signal::new(http_base, room, "watch", token);
        let http_base = http_base.to_owned();
        let mut viewer = Viewer { frames: frames.clone(), decoder, mid: None, last_keyframe_request: None, broken: true, tally: Tally::new("screen share watch") };
        let stopped = stop.clone();
        let thread = std::thread::Builder::new()
            .name("nrc-share-watch".into())
            .spawn(move || {
                let watched = Connection::open(&http_base, &signal, Direction::RecvOnly, &stopped).and_then(|connection| match connection {
                    Some(mut connection) => {
                        viewer.mid = Some(connection.mid);
                        let pumped = connection.pump(&stopped, &mut viewer);
                        viewer.tally.report_now();
                        pumped
                    }
                    None => Ok(()),
                });
                match watched {
                    Ok(()) => log::info!("screen share ended"),
                    Err(e) => log::warn!("screen share failed: {e}"),
                }
                if stopped.load(Ordering::Relaxed) {
                    signal.leave();
                }
            })
            .ok();
        Self { stop, frames, thread }
    }

    pub fn frames(&self) -> &Arc<LatestFrame> {
        &self.frames
    }

    pub fn is_running(&self) -> bool {
        self.thread.as_ref().is_some_and(|t| !t.is_finished())
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

struct Viewer {
    frames: Arc<LatestFrame>,
    decoder: Box<dyn Decoder>,
    mid: Option<Mid>,
    last_keyframe_request: Option<Instant>,
    broken: bool,
    tally: Tally,
}

impl Peer for Viewer {
    fn on_event(&mut self, rtc: &mut Rtc, event: Event) {
        match event {
            Event::MediaData(data) => self.on_media(rtc, &data),
            other => self.tally.link_stats(&other),
        }
    }

    fn tick(&mut self, _: &mut Rtc) -> Result<(), String> {
        self.tally.report_sometimes();
        self.decoder.failure().map_or(Ok(()), Err)
    }

    fn idle_wake(&self) -> Duration {
        IDLE_WAKE
    }
}

impl Viewer {
    fn on_media(&mut self, rtc: &mut Rtc, data: &MediaData) {
        self.tally.add("frames", 1);
        if !data.contiguous {
            self.tally.add("gaps", 1);
        }
        self.broken |= !data.contiguous;
        if self.broken && data.is_keyframe() {
            self.broken = false;
        }
        if self.broken {
            self.tally.add("skipped", 1);
            self.request_keyframe(rtc);
            return;
        }
        if self.decoder.decode(&data.data, &self.frames).is_err() {
            self.tally.add("decode_errors", 1);
            self.broken = true;
            self.request_keyframe(rtc);
        }
    }

    fn request_keyframe(&mut self, rtc: &mut Rtc) {
        let now = Instant::now();
        if self.last_keyframe_request.is_some_and(|t| now - t < KEYFRAME_THROTTLE) {
            return;
        }
        if let Some(mut writer) = self.mid.and_then(|mid| rtc.writer(mid)) {
            if writer.request_keyframe(None, KeyframeRequestKind::Pli).is_ok() {
                self.last_keyframe_request = Some(now);
                self.tally.add("plis_sent", 1);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct NoDecoder;

    impl Decoder for NoDecoder {
        fn decode(&mut self, _: &[u8], _: &LatestFrame) -> Result<bool, String> {
            Ok(false)
        }
    }

    #[test]
    fn starting_and_stopping_never_waits_for_the_network() {
        let started = Instant::now();
        let watch = Watch::start("http://10.255.255.1:8211", "room", "token", Box::new(NoDecoder));
        assert!(watch.is_running());
        drop(watch);
        assert!(started.elapsed() < Duration::from_millis(500), "took {:?}", started.elapsed());
    }
}
