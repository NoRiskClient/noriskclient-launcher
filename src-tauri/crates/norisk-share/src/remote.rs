use serde_json::json;

use crate::rtc::Signal;

pub struct RemoteWatch(Option<Signal>);

impl RemoteWatch {
    pub fn open(http_base: &str, room: &str, token: &str, offer: &str) -> Result<(Self, String), String> {
        let signal = Signal::new(http_base, room, "watch", token)?;
        let answer = signal.offer(json!({ "type": "offer", "sdp": offer }))?;
        let watch = Self(Some(signal));
        let sdp = answer["sdp"].as_str().ok_or("the share server sent no answer")?;
        Ok((watch, sdp.to_owned()))
    }
}

impl Drop for RemoteWatch {
    fn drop(&mut self) {
        if let Some(signal) = self.0.take() {
            signal.leave();
        }
    }
}
