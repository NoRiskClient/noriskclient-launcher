use crate::source::{Quality, ShareSource, SourceId, Thumbnail};

pub fn list_sources() -> Vec<ShareSource> {
    Vec::new()
}

pub fn thumbnail(_: SourceId, _: (u32, u32)) -> Option<Thumbnail> {
    None
}

pub struct Share;

impl Share {
    pub fn start(_: &str, _: &str, _: &str, _: SourceId, _: Quality) -> Self {
        Self
    }

    pub fn set_quality(&self, _: Quality) {}

    pub fn is_running(&self) -> bool {
        false
    }

    pub fn failure(&self) -> Option<String> {
        Some("screen sharing is not available on this system yet".into())
    }
}
