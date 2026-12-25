use crate::feature_flags::{self, FeatureFlags};
use norisk_voice::view::{VoicePhase, VoiceView};
use serde::Serialize;

const VOICE_FLAG: &str = "calls.voice";
const SCREEN_SHARE_FLAG: &str = "calls.screen-share";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CallFeatures {
    pub voice: bool,
    pub screen_share: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct VoiceState {
    pub enabled: bool,
    #[serde(flatten)]
    pub view: VoiceView,
}

impl CallFeatures {
    pub fn from_flags(flags: &FeatureFlags, default: bool) -> Self {
        let voice = flags.is_on_or(VOICE_FLAG, default);
        Self { voice, screen_share: voice && flags.is_on_or(SCREEN_SHARE_FLAG, default) }
    }

    pub fn current() -> Self {
        Self::from_flags(&feature_flags::snapshot(), cfg!(debug_assertions))
    }

    pub fn state_of(self, mut view: VoiceView) -> VoiceState {
        if !self.voice {
            view = VoiceView { phase: VoicePhase::Idle, group: None, moved_to: None, waiting: false, calls: Vec::new(), rings: Vec::new(), ..view };
        }
        if !self.screen_share {
            view.calls.iter_mut().for_each(|call| call.shares.clear());
        }
        VoiceState { enabled: self.voice, view }
    }
}
