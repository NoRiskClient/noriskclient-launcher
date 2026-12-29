use log::debug;
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::Value;

pub fn normalize(channel: &str, payload: Value) -> Option<Value> {
    let normalized = match channel.split_once(':') {
        Some(("messaging", kind)) => super::v1::live_event(kind, payload),
        Some(("nrc_chat", kind)) => super::v2::live_event(kind, payload),
        _ => Some(payload),
    };
    if normalized.is_none() {
        debug!("[Chat] Dropped malformed live event on {}", channel);
    }
    normalized
}

pub(super) fn map<T: DeserializeOwned, U: Serialize>(payload: Value, convert: impl FnOnce(T) -> U) -> Option<Value> {
    let parsed = serde_json::from_value::<T>(payload).ok()?;
    serde_json::to_value(convert(parsed)).ok()
}
