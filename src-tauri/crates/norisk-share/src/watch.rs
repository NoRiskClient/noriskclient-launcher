use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use str0m::channel::ChannelId;
use str0m::media::{Direction, KeyframeRequestKind, MediaData, Mid};
use str0m::{Event, Rtc};

use crate::decode::Decoder;
use crate::frame::LatestFrame;
use crate::layer::Layer;
use crate::receive::Waker;
use crate::rtc::{Connection, Peer, Signal};
use crate::stats::Tally;

const IDLE_WAKE: Duration = Duration::from_millis(100);
const KEYFRAME_THROTTLE: Duration = Duration::from_millis(500);

pub struct Watch {
    stop: Arc<AtomicBool>,
    frames: Arc<LatestFrame>,
    layer: Arc<AtomicU8>,
    waker: Waker,
    thread: Option<JoinHandle<()>>,
}

impl Watch {
    pub fn start(http_base: &str, room: &str, token: &str, decoder: Box<dyn Decoder>) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let frames = Arc::new(LatestFrame::default());
        let signal = Signal::new(http_base, room, "watch", token);
        let http_base = http_base.to_owned();
        let layer = Arc::new(AtomicU8::new(Layer::Low as u8));
        let mut viewer = Viewer {
            frames: frames.clone(),
            decoder,
            mid: None,
            channel: None,
            open: false,
            layer: layer.clone(),
            told: None,
            switching: None,
            last_keyframe_request: None,
            broken: true,
            tally: Tally::new("screen share watch"),
        };
        let waker = Waker::default();
        let woken = waker.clone();
        let stopped = stop.clone();
        let thread = std::thread::Builder::new()
            .name("nrc-share-watch".into())
            .spawn(move || {
                let watched = Connection::open(&http_base, &signal, Direction::RecvOnly, None, woken, &stopped).and_then(|connection| match connection {
                    Some(mut connection) => {
                        viewer.mid = Some(connection.mid);
                        viewer.channel = Some(connection.channel);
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
        Self { stop, frames, layer, waker, thread }
    }

    pub fn set_layer(&self, layer: Layer) {
        if self.layer.swap(layer as u8, Ordering::Relaxed) != layer as u8 {
            self.waker.wake();
        }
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
        self.waker.wake();
    }
}

struct Viewer {
    frames: Arc<LatestFrame>,
    decoder: Box<dyn Decoder>,
    mid: Option<Mid>,
    channel: Option<ChannelId>,
    open: bool,
    layer: Arc<AtomicU8>,
    told: Option<Layer>,
    switching: Option<(Instant, (u32, u32))>,
    last_keyframe_request: Option<Instant>,
    broken: bool,
    tally: Tally,
}

impl Peer for Viewer {
    fn on_event(&mut self, rtc: &mut Rtc, event: Event) {
        match event {
            Event::MediaData(data) => self.on_media(rtc, &data),
            Event::ChannelOpen(id, _) if Some(id) == self.channel => self.open = true,
            other => self.tally.link_stats(&other),
        }
    }

    fn tick(&mut self, rtc: &mut Rtc) -> Result<(), String> {
        self.tally.report_sometimes();
        self.ask_layer(rtc);
        self.decoder.failure().map_or(Ok(()), Err)
    }

    fn idle_wake(&self) -> Duration {
        IDLE_WAKE
    }
}

impl Viewer {
    fn on_media(&mut self, rtc: &mut Rtc, data: &MediaData) {
        self.tally.add("frames", 1);
        self.tally.add("bytes", data.data.len() as u64);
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
        let decoded = self.decoder.decode(&data.data, &self.frames);
        self.note_switch();
        if decoded.is_err() {
            self.tally.add("decode_errors", 1);
            self.broken = true;
            self.request_keyframe(rtc);
        }
    }

    fn ask_layer(&mut self, rtc: &mut Rtc) {
        let wanted = if self.layer.load(Ordering::Relaxed) == Layer::High as u8 { Layer::High } else { Layer::Low };
        if !self.open || self.told == Some(wanted) {
            return;
        }
        let Some(mut channel) = self.channel.and_then(|id| rtc.channel(id)) else { return };
        if channel.write(false, wanted.request()).is_ok() {
            if self.told.is_some() {
                self.switching = Some((Instant::now(), self.frames.size()));
            }
            self.told = Some(wanted);
        }
    }

    fn note_switch(&mut self) {
        let Some((asked, size)) = self.switching else { return };
        let now = self.frames.size();
        if now != size {
            log::info!("screen share layer switched to {}x{} in {} ms", now.0, now.1, asked.elapsed().as_millis());
            self.switching = None;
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
