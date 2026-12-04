use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::time::{Duration, Instant};
use url::Url;

pub const ADS_FLAG: &str = "launcher.ads";
pub const ADS_WEBVIEW_LABEL: &str = "ads";

pub fn is_ad_webview(label: &str) -> bool {
    label == ADS_WEBVIEW_LABEL
}
pub const MAIN_AD_SLOT: &str = "play-news";
pub const FRIENDS_AD_SLOT: &str = "friends-rail";
pub const LOG_AD_SLOT: &str = "log-rail";
pub const CHAT_AD_SLOT: &str = "chat-rail";
pub const AD_SLOTS: &[&str] = &[MAIN_AD_SLOT, FRIENDS_AD_SLOT, LOG_AD_SLOT, CHAT_AD_SLOT];

pub const MAIN_WINDOW: &str = crate::utils::main_window::LABEL;
pub const FRIENDS_WINDOW: &str = crate::utils::friends_window::LABEL;
pub const LOG_WINDOW: &str = crate::commands::process_command::MINECRAFT_LOG_WINDOW;
pub const CHAT_WINDOW_PREFIX: &str = crate::utils::friends_window::CHAT_LABEL_PREFIX;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct SlotId {
    pub slot: String,
    pub window: String,
}

pub fn hosts_slot(window: &str, slot: &str) -> bool {
    match slot {
        MAIN_AD_SLOT => window == MAIN_WINDOW,
        FRIENDS_AD_SLOT => window == FRIENDS_WINDOW,
        LOG_AD_SLOT => window == LOG_WINDOW,
        CHAT_AD_SLOT => window.strip_prefix(CHAT_WINDOW_PREFIX).is_some_and(|rest| !rest.is_empty()),
        _ => false,
    }
}

pub fn is_ad_host(window: &str) -> bool {
    AD_SLOTS.iter().any(|slot| hosts_slot(window, slot))
}

pub fn pick_slot<'a>(
    candidates: &[&'a SlotId],
    focused_window: Option<&str>,
    current: Option<&SlotId>,
) -> Option<&'a SlotId> {
    if let Some(focused) = focused_window {
        if let Some(slot) = candidates.iter().find(|slot| slot.window == focused) {
            return Some(slot);
        }
    }
    if let Some(slot) = current.and_then(|current| candidates.iter().find(|slot| **slot == current)) {
        return Some(slot);
    }
    candidates
        .iter()
        .find(|slot| slot.window == MAIN_WINDOW)
        .or_else(|| candidates.first())
        .copied()
}

pub fn same_ad_size(a: &Url, b: &Url) -> bool {
    let size = |url: &Url| url.query_pairs().find(|(key, _)| key == "size").map(|(_, value)| value.into_owned());
    size(a).is_some() && size(a) == size(b)
}
pub const CONSENT_SLOT: &str = "consent";
pub const ALLOWED_AD_HOSTS: &[&str] = &["ads.norisk.gg"];
pub const CLICK_WINDOW: Duration = Duration::from_millis(3000);
pub const OPEN_INTERVAL: Duration = Duration::from_secs(2);
pub const RELOAD_INTERVAL: Duration = Duration::from_secs(30);
pub const MAX_AD_URL_LEN: usize = 16384;
pub const ADS_USER_AGENT: &str = concat!(
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 ",
    "(KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36 NoRiskClient/",
    env!("CARGO_PKG_VERSION")
);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct AdSize {
    pub width: u32,
    pub height: u32,
}


#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdSlot {
    pub placement: String,
    pub size: AdSize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdsConfig {
    pub page_url: Url,
    pub slots: BTreeMap<String, AdSlot>,
}

#[derive(Deserialize)]
pub struct AdsSwitch {
    #[serde(default = "switched_on")]
    enabled: bool,
}

fn switched_on() -> bool {
    true
}

pub fn ads_config(switch: Option<AdsSwitch>) -> Option<AdsConfig> {
    switch.is_none_or(|switch| switch.enabled).then(builtin_config)
}

pub fn builtin_config() -> AdsConfig {
    const RECTANGLE: AdSize = AdSize { width: 300, height: 250 };
    const HALF_PAGE: AdSize = AdSize { width: 300, height: 600 };
    let slot = |placement: &str, size| AdSlot { placement: placement.to_string(), size };
    AdsConfig {
        page_url: Url::parse("https://ads.norisk.gg/launcher.html").expect("built-in ad page is a valid url"),
        slots: BTreeMap::from([
            (MAIN_AD_SLOT.to_string(), slot("right-rail-1", RECTANGLE)),
            (FRIENDS_AD_SLOT.to_string(), slot("right-rail-1", RECTANGLE)),
            (LOG_AD_SLOT.to_string(), slot("left-rail-1", RECTANGLE)),
            (CHAT_AD_SLOT.to_string(), slot("left-rail-2", HALF_PAGE)),
        ]),
    }
}

impl AdsConfig {
    pub fn sizes(&self) -> BTreeMap<String, AdSize> {
        self.slots
            .iter()
            .map(|(name, slot)| (name.clone(), slot.size))
            .collect()
    }

    pub fn ad_url(&self, slot_name: &str) -> Option<Url> {
        let slot = if slot_name == CONSENT_SLOT {
            self.slots.values().next()?
        } else {
            self.slots.get(slot_name)?
        };
        let mut url = self.page_url.clone();
        url.set_fragment(None);
        {
            let mut query = url.query_pairs_mut();
            query
                .clear()
                .append_pair("placement", &slot.placement)
                .append_pair("size", &format!("{}x{}", slot.size.width, slot.size.height));
        }
        Some(url)
    }
}

pub fn is_ad_origin(url: &Url) -> bool {
    url.scheme() == "https"
        && url.username().is_empty()
        && url.password().is_none()
        && url.port().is_none()
        && url
            .host_str()
            .is_some_and(|host| ALLOWED_AD_HOSTS.contains(&host))
}

pub fn shows_ads(config: Option<&AdsConfig>, norisk_plus: Option<bool>, plus_sees_ads: bool, os: &str) -> bool {
    config.is_some() && (plus_sees_ads || norisk_plus == Some(false))
        && os == "windows"
}

pub fn navigation_allowed(url: &Url) -> bool {
    match url.scheme() {
        "about" => true,
        "http" | "https" => is_ad_origin(url),
        _ => false,
    }
}

pub fn ad_page_ipc_allowed(webview_label: &str, page: Option<&Url>) -> bool {
    is_ad_webview(webview_label) && page.is_some_and(is_ad_origin)
}

pub fn reload_delay(last_load: Option<Instant>, now: Instant) -> Duration {
    last_load.map_or(Duration::ZERO, |loaded| {
        RELOAD_INTERVAL.saturating_sub(now.saturating_duration_since(loaded))
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkRejection {
    NotAWebLink,
    NoClick,
    TooSoon,
}

#[derive(Debug, Default)]
pub struct ClickGate {
    last_click: Option<Instant>,
    last_open: Option<Instant>,
    waiting: Option<(Url, Instant)>,
}

impl ClickGate {
    pub fn record_click(&mut self, now: Instant) -> Option<Url> {
        self.last_click = Some(now);
        let (url, arrived) = self.waiting.take()?;
        if now.saturating_duration_since(arrived) > CLICK_WINDOW {
            return None;
        }
        self.admit(url.as_str(), now).ok()
    }

    pub fn admit(&mut self, url: &str, now: Instant) -> Result<Url, LinkRejection> {
        if url.len() > MAX_AD_URL_LEN {
            return Err(LinkRejection::NotAWebLink);
        }
        let url = Url::parse(url)
            .ok()
            .filter(|u| matches!(u.scheme(), "http" | "https") && u.host_str().is_some())
            .ok_or(LinkRejection::NotAWebLink)?;
        let fresh_click = self
            .last_click
            .take()
            .is_some_and(|clicked| now.saturating_duration_since(clicked) <= CLICK_WINDOW);
        if !fresh_click {
            self.waiting = Some((url, now));
            return Err(LinkRejection::NoClick);
        }
        if self
            .last_open
            .is_some_and(|opened| now.saturating_duration_since(opened) < OPEN_INTERVAL)
        {
            return Err(LinkRejection::TooSoon);
        }
        self.last_open = Some(now);
        Ok(url)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ConsentMode {
    #[default]
    Closed,
    Prompt,
    Dialog,
}

impl ConsentMode {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "closed" => Some(Self::Closed),
            "prompt" => Some(Self::Prompt),
            "dialog" => Some(Self::Dialog),
            _ => None,
        }
    }
}

pub fn accepts_page_mode(
    current: ConsentMode,
    launcher_opened_dialog: bool,
    next: ConsentMode,
) -> bool {
    next != ConsentMode::Dialog || launcher_opened_dialog || current != ConsentMode::Closed
}

pub fn dialog_lost_on_load(current: ConsentMode, launcher_reopening: bool) -> bool {
    current == ConsentMode::Dialog && !launcher_reopening
}

pub fn reload_after_consent(
    previous: ConsentMode,
    next: ConsentMode,
    managed_from_prompt: bool,
) -> bool {
    next == ConsentMode::Closed
        && (previous == ConsentMode::Prompt
            || (previous == ConsentMode::Dialog && managed_from_prompt))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConsentAction {
    Accept,
    Reject,
    Customize,
}

impl ConsentAction {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "accept" => Some(Self::Accept),
            "reject" => Some(Self::Reject),
            "customize" => Some(Self::Customize),
            _ => None,
        }
    }

    pub fn page_name(self) -> &'static str {
        match self {
            Self::Accept => "accept",
            Self::Reject => "reject",
            Self::Customize => "customize",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub struct AdRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

pub fn consent_rect(window_width: f64, window_height: f64) -> AdRect {
    AdRect {
        x: 0.0,
        y: 0.0,
        width: window_width.max(1.0),
        height: window_height.max(1.0),
    }
}

pub const OCCLUSION_LIMIT: f64 = 0.5;
const OCCLUSION_SAMPLES: i32 = 12;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScreenRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl ScreenRect {
    fn contains(&self, x: f64, y: f64) -> bool {
        f64::from(self.left) <= x
            && x < f64::from(self.right)
            && f64::from(self.top) <= y
            && y < f64::from(self.bottom)
    }
}

pub fn is_occluded(ad: ScreenRect, windows_above: &[ScreenRect]) -> bool {
    let width = f64::from(ad.right - ad.left);
    let height = f64::from(ad.bottom - ad.top);
    if width <= 0.0 || height <= 0.0 || windows_above.is_empty() {
        return false;
    }
    let step = |i: i32| (f64::from(i) + 0.5) / f64::from(OCCLUSION_SAMPLES);
    let covered = (0..OCCLUSION_SAMPLES)
        .flat_map(|i| (0..OCCLUSION_SAMPLES).map(move |j| (i, j)))
        .filter(|&(i, j)| {
            let x = f64::from(ad.left) + step(i) * width;
            let y = f64::from(ad.top) + step(j) * height;
            windows_above.iter().any(|w| w.contains(x, y))
        })
        .count();
    covered as f64 / f64::from(OCCLUSION_SAMPLES * OCCLUSION_SAMPLES) >= OCCLUSION_LIMIT
}

pub const PROFILE_PURPOSES: [u32; 2] = [3, 4];
const MAX_PURPOSES: usize = 64;

pub fn personalized_ads(consented_purposes: &[u32]) -> bool {
    consented_purposes.len() <= MAX_PURPOSES
        && PROFILE_PURPOSES
            .iter()
            .all(|purpose| consented_purposes.contains(purpose))
}
