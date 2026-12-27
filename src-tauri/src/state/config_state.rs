use crate::config::{ProjectDirsExt, LAUNCHER_DIRECTORY, update_custom_game_dir};
use crate::error::{AppError, Result};
use crate::state::post_init::PostInitializationHandler;
#[cfg(desktop)]
use crate::state::profile_state::MemorySettings;
use crate::utils::api_base;
use crate::utils::file_utils::read_file_content_lossy;
use async_trait::async_trait;
use log::{debug, error, info, trace, warn};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::fs;
use tokio::sync::{Mutex, RwLock};
use uuid::Uuid;

const CONFIG_FILENAME: &str = "launcher_config.json";
pub const CONFIG_CURRENT_VERSION: u32 = 2;

/// Game initialization hooks
#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq)]
pub struct Hooks {
    pub pre_launch: Option<String>,
    pub wrapper: Option<String>,
    pub post_exit: Option<String>,
}

/// Referral tracking state - keeps code even after redemption for tracing
#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq)]
pub struct ReferralState {
    /// The download UUID from the installer filename
    pub code: String,
    /// Whether the code has been successfully reported to backend
    #[serde(default)]
    pub redeemed: bool,
    /// Timestamp when the code was redeemed
    #[serde(default)]
    pub redeemed_at: Option<i64>,
    /// Account UUID that redeemed the code
    #[serde(default)]
    pub redeemed_by_account: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum QualityPreset {
    Low,
    #[default]
    Standard,
    High,
    Custom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QualitySpec {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub bitrate_kbps: u32,
}

const MIN_WIDTH: u32 = 160;
const MAX_WIDTH: u32 = 3840;
const MIN_HEIGHT: u32 = 120;
pub const MAX_HEIGHT: u32 = 2160;
pub const MIN_FPS: u32 = 10;
const MAX_FPS: u32 = 240;
const MIN_BITRATE_KBPS: u32 = 500;
pub const MAX_BITRATE_KBPS: u32 = 200_000;

pub const MIN_CLIP_SECONDS: u32 = 5;
pub const MAX_CLIP_SECONDS: u32 = 120;

pub const BUFFER_HEADROOM_SECONDS: u32 = 5;

impl QualityPreset {
    pub fn spec(&self) -> Option<QualitySpec> {
        match self {
            QualityPreset::Low => Some(QualitySpec { width: 640, height: 360, fps: 24, bitrate_kbps: 2_000 }),
            QualityPreset::Standard => Some(QualitySpec { width: 1280, height: 720, fps: 60, bitrate_kbps: 7_000 }),
            QualityPreset::High => Some(QualitySpec { width: 1920, height: 1080, fps: 60, bitrate_kbps: 12_000 }),
            QualityPreset::Custom => None,
        }
    }

    pub fn matching(spec: QualitySpec) -> QualityPreset {
        for preset in [QualityPreset::Low, QualityPreset::Standard, QualityPreset::High] {
            if preset.spec() == Some(spec) {
                return preset;
            }
        }
        QualityPreset::Custom
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct ClipConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub quality: Option<QualityPreset>,
    #[serde(default = "default_clip_width")]
    pub width: u32,
    #[serde(default = "default_clip_height")]
    pub height: u32,
    #[serde(default = "default_clip_fps")]
    pub fps: u32,
    #[serde(default = "default_clip_bitrate")]
    pub bitrate_kbps: u32,
    #[serde(default)]
    pub codec: norisk_ipc::ClipCodec,
    #[serde(default = "default_clip_encoder")]
    pub encoder: String,
    #[serde(default = "default_true_bool")]
    pub capture_audio: bool,
    #[serde(default)]
    pub audio_source: norisk_ipc::AudioSourceChoice,
    #[serde(default)]
    pub audio_device_id: Option<String>,
    #[serde(default = "default_volume")]
    pub game_volume: u32,
    #[serde(default = "default_volume")]
    pub other_volume: u32,
    #[serde(default)]
    pub capture_microphone: bool,
    #[serde(default)]
    pub microphone_device_id: Option<String>,
    #[serde(default = "default_volume")]
    pub microphone_volume: u32,
    #[serde(default)]
    pub microphone_denoise: bool,
    #[serde(default)]
    pub microphone_mono: bool,
    #[serde(default)]
    pub excluded_audio_executable: Option<String>,
    #[serde(default)]
    pub output_dir: Option<PathBuf>,
    #[serde(default = "default_clip_max_storage_gb")]
    pub max_storage_gb: u32,
    #[serde(default = "default_clip_pre_roll")]
    pub pre_roll_seconds: u32,
    #[serde(default)]
    pub post_roll_seconds: u32,
    #[serde(default = "default_clip_hotkey_save")]
    pub hotkey_save: String,
    #[serde(default = "default_clip_hotkey_toggle")]
    pub hotkey_toggle: String,
    #[serde(default)]
    pub other_game: Option<OtherGame>,
    #[serde(default)]
    pub other_screen: Option<OtherScreen>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct OtherGame {
    pub executable: String,
    pub name: String,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct OtherScreen {
    pub device: String,
    pub name: String,
}

impl Default for ClipConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            quality: Some(QualityPreset::default()),
            width: default_clip_width(),
            height: default_clip_height(),
            fps: default_clip_fps(),
            bitrate_kbps: default_clip_bitrate(),
            codec: norisk_ipc::ClipCodec::default(),
            encoder: default_clip_encoder(),
            capture_audio: true,
            audio_source: norisk_ipc::AudioSourceChoice::default(),
            audio_device_id: None,
            game_volume: default_volume(),
            other_volume: default_volume(),
            capture_microphone: false,
            microphone_device_id: None,
            microphone_volume: default_volume(),
            microphone_denoise: false,
            microphone_mono: false,
            excluded_audio_executable: None,
            output_dir: None,
            max_storage_gb: default_clip_max_storage_gb(),
            pre_roll_seconds: default_clip_pre_roll(),
            post_roll_seconds: 0,
            hotkey_save: default_clip_hotkey_save(),
            hotkey_toggle: default_clip_hotkey_toggle(),
            other_game: None,
            other_screen: None,
        }
    }
}

impl ClipConfig {
    pub fn move_pause_key_off_shift(&mut self) -> bool {
        let moved = self.hotkey_save == "F8" && self.hotkey_toggle == "Shift+F8";
        if moved {
            self.hotkey_toggle = default_clip_hotkey_toggle();
        }
        moved
    }

    pub fn records(&self, executable: &str) -> bool {
        self.other_game
            .as_ref()
            .is_some_and(|game| game.executable.eq_ignore_ascii_case(executable))
    }

    pub fn resolved_output_dir(&self) -> PathBuf {
        self.output_dir
            .clone()
            .unwrap_or_else(|| LAUNCHER_DIRECTORY.root_dir().join("clips"))
    }

    pub fn normalize(&mut self) {
        if self.quality.is_none() {
            self.quality = Some(QualityPreset::matching(QualitySpec {
                width: self.width,
                height: self.height,
                fps: self.fps,
                bitrate_kbps: self.bitrate_kbps,
            }));
        }
    }

    pub fn preset(&self) -> QualityPreset {
        self.quality.unwrap_or_else(|| {
            QualityPreset::matching(QualitySpec {
                width: self.width,
                height: self.height,
                fps: self.fps,
                bitrate_kbps: self.bitrate_kbps,
            })
        })
    }

    pub fn effective_quality(&self) -> QualitySpec {
        self.preset().spec().unwrap_or(QualitySpec {
            width: self.width.clamp(MIN_WIDTH, MAX_WIDTH) & !1,
            height: self.height.clamp(MIN_HEIGHT, MAX_HEIGHT) & !1,
            fps: self.fps.clamp(MIN_FPS, MAX_FPS),
            bitrate_kbps: self.bitrate_kbps.clamp(MIN_BITRATE_KBPS, MAX_BITRATE_KBPS),
        })
    }

    pub fn effective_buffer_seconds(&self) -> u32 {
        self.pre_roll_seconds
            .saturating_add(BUFFER_HEADROOM_SECONDS)
            .clamp(MIN_CLIP_SECONDS, MAX_CLIP_SECONDS + BUFFER_HEADROOM_SECONDS)
    }

    pub fn to_capture_config(&self) -> norisk_ipc::CaptureConfig {
        use norisk_ipc::EncoderPreference;
        let quality = self.effective_quality();
        norisk_ipc::CaptureConfig {
            width: quality.width,
            height: quality.height,
            fps: quality.fps,
            bitrate_kbps: quality.bitrate_kbps,
            buffer_seconds: self.effective_buffer_seconds(),
            gop_seconds: 2.0,
            codec: self.codec,
            encoder: match self.encoder.as_str() {
                "nvenc" => EncoderPreference::Nvenc,
                "amf" => EncoderPreference::Amf,
                "quick_sync" => EncoderPreference::QuickSync,
                "video_toolbox" => EncoderPreference::VideoToolbox,
                "software" => EncoderPreference::Software,
                _ => EncoderPreference::Auto,
            },
            capture_audio: self.capture_audio,
            audio_source: self.audio_source,
            audio_device_id: self.audio_device_id.clone(),
            game_volume: self.game_volume,
            other_volume: self.other_volume,
            capture_microphone: self.capture_microphone,
            microphone_device_id: self.microphone_device_id.clone(),
            microphone_volume: self.microphone_volume,
            microphone_denoise: self.microphone_denoise,
            microphone_mono: self.microphone_mono,
            excluded_audio_executable: self.excluded_audio_executable.clone(),
            output_dir: self.resolved_output_dir(),
        }
    }
}

fn default_clip_spec() -> QualitySpec {
    QualityPreset::default()
        .spec()
        .expect("the default preset is never Custom")
}
fn default_clip_width() -> u32 {
    default_clip_spec().width
}
fn default_clip_height() -> u32 {
    default_clip_spec().height
}
fn default_clip_fps() -> u32 {
    default_clip_spec().fps
}
fn default_clip_bitrate() -> u32 {
    default_clip_spec().bitrate_kbps
}
fn default_volume() -> u32 {
    100
}
fn default_clip_encoder() -> String {
    "auto".to_string()
}
fn default_clip_max_storage_gb() -> u32 {
    20
}

fn default_clip_pre_roll() -> u32 {
    30
}
fn default_clip_hotkey_save() -> String {
    "F8".to_string()
}
fn default_clip_hotkey_toggle() -> String {
    "Alt+F8".to_string()
}
fn default_true_bool() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LauncherConfig {
    #[serde(default = "first_config_version")]
    pub version: u32,
    #[serde(default)]
    pub is_experimental: bool,
    #[serde(default)]
    pub dev_server: Option<String>,
    // Add more configuration options as needed:
    #[serde(default)]
    pub auto_check_updates: bool,
    #[serde(default = "default_concurrent_downloads")]
    pub concurrent_downloads: usize,
    #[serde(default = "default_discord_presence")]
    pub enable_discord_presence: bool,
    #[serde(default)]
    pub check_beta_channel: bool,
    #[serde(default = "default_profile_grouping_criterion")]
    pub profile_grouping_criterion: Option<String>,
    #[serde(default = "default_open_logs_after_starting")]
    pub open_logs_after_starting: bool,
    #[serde(default = "default_concurrent_io_limit")]
    pub concurrent_io_limit: usize,
    #[serde(default)]
    pub last_played_profile: Option<Uuid>,
    #[serde(default)]
    pub hooks: Hooks,
    #[serde(default = "default_hide_on_process_start")]
    pub hide_on_process_start: bool,
    #[serde(default)]
    pub close_to_tray: bool,
    #[serde(default)]
    pub sandbox: crate::minecraft::launch::sandbox::SandboxSettings,
    #[cfg(desktop)]
    #[serde(default = "default_global_memory_settings")]
    pub global_memory_settings: MemorySettings,
    #[deprecated(note = "replaced by `global_jvm_args` + `use_global_jvm_args`; only read to migrate old configs")]
    #[serde(default, skip_serializing)]
    pub global_custom_jvm_args: Option<String>,
    #[serde(default)]
    pub use_global_jvm_args: bool,
    #[serde(default)]
    pub global_jvm_args: String,
    #[serde(default)]
    pub custom_game_directory: Option<PathBuf>,
    #[serde(default = "default_enable_analytics")]
    pub enable_analytics: bool,
    #[serde(default = "default_use_browser_based_login")]
    pub use_browser_based_login: bool,
    #[serde(default = "default_cache_natives_extraction")]
    pub cache_natives_extraction: bool,
    /// Referral tracking state - code stays even after redemption
    #[serde(default)]
    pub referral_state: Option<ReferralState>,
    /// Pack rollout override: "auto" | "off" | "on"
    #[serde(default = "default_pack_rollout_override")]
    pub pack_rollout_override: String,
    #[serde(default)]
    pub clips: ClipConfig,
    #[serde(default)]
    pub log_level: LogLevel,
    #[serde(default)]
    pub streamer_mode: StreamerMode,
    #[serde(default)]
    pub voice: VoiceConfig,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default)]
pub struct VoiceConfig {
    #[serde(default)]
    pub input_device: Option<String>,
    #[serde(default)]
    pub output_device: Option<String>,
    #[serde(default, flatten)]
    pub tuning: VoiceTuning,
    #[serde(default, skip_serializing_if = "std::collections::HashMap::is_empty")]
    pub peers: std::collections::HashMap<Uuid, PeerVoice>,
}

impl VoiceConfig {
    pub fn set_peer(&mut self, player: Uuid, peer: PeerVoice) {
        let peer = peer.clamped();
        if peer == PeerVoice::default() {
            self.peers.remove(&player);
        } else {
            self.peers.insert(player, peer);
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(default)]
pub struct PeerVoice {
    pub volume: u16,
    pub muted: bool,
}

impl PeerVoice {
    pub fn clamped(self) -> Self {
        Self { volume: self.volume.min(VoiceTuning::MAX_VOLUME), ..self }
    }

    pub fn gain(self) -> f32 {
        if self.muted { 0.0 } else { f32::from(self.volume) / 100.0 }
    }
}

impl Default for PeerVoice {
    fn default() -> Self {
        Self { volume: 100, muted: false }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(default)]
pub struct VoiceTuning {
    pub input_volume: u16,
    pub output_volume: u16,
    pub noise_suppression: bool,
    pub threshold_db: i16,
    pub sound_volume: u16,
}

impl VoiceTuning {
    pub const MAX_VOLUME: u16 = 200;
    pub const MAX_SOUND_VOLUME: u16 = 100;
    pub const MIN_THRESHOLD_DB: i16 = -60;

    pub fn clamped(self) -> Self {
        Self {
            input_volume: self.input_volume.min(Self::MAX_VOLUME),
            output_volume: self.output_volume.min(Self::MAX_VOLUME),
            threshold_db: self.threshold_db.clamp(Self::MIN_THRESHOLD_DB, 0),
            sound_volume: self.sound_volume.min(Self::MAX_SOUND_VOLUME),
            ..self
        }
    }
}

impl Default for VoiceTuning {
    fn default() -> Self {
        Self { input_volume: 100, output_volume: 100, noise_suppression: true, threshold_db: norisk_voice::audio::DEFAULT_THRESHOLD_DB as i16, sound_volume: Self::MAX_SOUND_VOLUME }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum StreamerMode {
    Off,
    #[default]
    Auto,
    Always,
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum LogLevel {
    Error,
    Warn,
    Info,
    #[default]
    Debug,
    Trace,
}

impl From<LogLevel> for log::LevelFilter {
    fn from(level: LogLevel) -> Self {
        match level {
            LogLevel::Error => log::LevelFilter::Error,
            LogLevel::Warn => log::LevelFilter::Warn,
            LogLevel::Info => log::LevelFilter::Info,
            LogLevel::Debug => log::LevelFilter::Debug,
            LogLevel::Trace => log::LevelFilter::Trace,
        }
    }
}

fn first_config_version() -> u32 {
    1
}

fn default_concurrent_downloads() -> usize {
    5
}

fn default_discord_presence() -> bool {
    true
}

fn default_profile_grouping_criterion() -> Option<String> {
    Some("group".to_string()) // Default to "group"
}

fn default_open_logs_after_starting() -> bool {
    true
}

fn default_concurrent_io_limit() -> usize {
    10 // Default based on CONCURRENT_IO_LIMIT in state_manager.rs
}

fn default_hide_on_process_start() -> bool {
    false
}

#[cfg(desktop)]
fn default_global_memory_settings() -> MemorySettings {
    const PREVIOUS_DEFAULT_MB: u32 = 3072;
    MemorySettings {
        min: PREVIOUS_DEFAULT_MB,
        max: crate::state::profile_state::default_memory_max_mb().max(PREVIOUS_DEFAULT_MB),
    }
}

fn default_enable_analytics() -> bool {
    false
}

fn default_use_browser_based_login() -> bool {
    false
}

fn default_cache_natives_extraction() -> bool {
    true
}

fn default_pack_rollout_override() -> String {
    "auto".to_string()
}

impl LauncherConfig {
    pub fn backend_domain(&self) -> String {
        let dev_server = self.dev_server.as_deref().and_then(api_base::normalize_dev_server);
        api_base::hosted_domain(self.is_experimental, dev_server.as_deref())
    }

    #[allow(deprecated)]
    pub fn migrate_legacy_jvm_args(&mut self) {
        if let Some(args) = self.global_custom_jvm_args.take().filter(|args| !args.trim().is_empty()) {
            if self.global_jvm_args.is_empty() {
                self.global_jvm_args = args;
                self.use_global_jvm_args = true;
            }
        }
    }

    #[cfg(desktop)]
    pub fn enabled_global_jvm_args(&self) -> Option<&str> {
        crate::state::profile_state::enabled_jvm_args(self.use_global_jvm_args, &self.global_jvm_args)
    }

    pub fn upgrade(&mut self) -> bool {
        let start = self.version;
        if self.version < 2 {
            self.clips.move_pause_key_off_shift();
            self.version = 2;
        }
        self.version != start
    }
}

#[allow(deprecated)]
impl Default for LauncherConfig {
    fn default() -> Self {
        Self {
            version: CONFIG_CURRENT_VERSION,
            is_experimental: false,
            dev_server: None,
            auto_check_updates: true,
            concurrent_downloads: default_concurrent_downloads(),
            enable_discord_presence: default_discord_presence(),
            check_beta_channel: false,
            profile_grouping_criterion: default_profile_grouping_criterion(),
            open_logs_after_starting: default_open_logs_after_starting(),
            concurrent_io_limit: default_concurrent_io_limit(),
            last_played_profile: None,
            hooks: Hooks::default(),
            hide_on_process_start: default_hide_on_process_start(),
            close_to_tray: false,
            sandbox: Default::default(),
            #[cfg(desktop)]
            global_memory_settings: default_global_memory_settings(),
            global_custom_jvm_args: None,
            use_global_jvm_args: false,
            global_jvm_args: String::new(),
            custom_game_directory: None,
            enable_analytics: default_enable_analytics(),
            use_browser_based_login: default_use_browser_based_login(),
            cache_natives_extraction: default_cache_natives_extraction(),
            referral_state: None,
            pack_rollout_override: default_pack_rollout_override(),
            clips: ClipConfig::default(),
            log_level: LogLevel::default(),
            streamer_mode: StreamerMode::default(),
            voice: VoiceConfig::default(),
        }
    }
}

pub struct ConfigManager {
    config: Arc<RwLock<LauncherConfig>>,
    config_path: PathBuf,
    save_lock: Mutex<()>,
}

impl ConfigManager {
    pub fn new() -> Result<Self> {
        let config_path = LAUNCHER_DIRECTORY.root_dir().join(CONFIG_FILENAME);
        trace!(
            "ConfigManager: Initializing with path: {:?} (config loading deferred)",
            config_path
        );

        Ok(Self {
            config: Arc::new(RwLock::new(LauncherConfig::default())),
            config_path,
            save_lock: Mutex::new(()),
        })
    }

    async fn load_config_internal(&self) -> Result<()> {
        if !self.config_path.exists() {
            info!("Config file not found, using default configuration");
            // Save the default config
            self.save_config().await?;
            return Ok(());
        }

        trace!(
            "Loading launcher configuration from: {:?}",
            self.config_path
        );
        let config_data = read_file_content_lossy(&self.config_path).await?;

        match serde_json::from_str::<LauncherConfig>(&config_data) {
            Ok(mut loaded_config) => {
                info!("Successfully loaded launcher configuration");
                debug!("Loaded config: {:?}", loaded_config);

                loaded_config.clips.normalize();
                loaded_config.migrate_legacy_jvm_args();
                let upgraded = loaded_config.upgrade();

                // Update the stored config
                let mut config = self.config.write().await;
                *config = loaded_config.clone();
                CLOSE_TO_TRAY.store(loaded_config.close_to_tray, Ordering::Relaxed);
                api_base::set_dev_server(loaded_config.dev_server.as_deref());

                // Update cache
                update_custom_game_dir(loaded_config.custom_game_directory);

                drop(config);
                if upgraded {
                    info!("Upgraded the launcher configuration to version {CONFIG_CURRENT_VERSION}");
                    self.save_config().await?;
                }
            }
            Err(e) => {
                error!("Failed to parse config file: {}", e);
                warn!("Attempting to migrate or preserve existing settings...");

                // Try to parse as generic JSON first to preserve user settings
                match serde_json::from_str::<serde_json::Value>(&config_data) {
                    Ok(json_value) => {
                        info!("Config file is valid JSON, attempting migration...");

                        // Create backup of original config
                        let backup_path = self.config_path.with_extension("json.backup");
                        if let Err(backup_err) = fs::copy(&self.config_path, &backup_path).await {
                            warn!("Failed to create config backup: {}", backup_err);
                        } else {
                            info!("Created config backup at: {:?}", backup_path);
                        }

                        // Start with default config and try to migrate settings
                        let mut migrated_config = LauncherConfig::default();

                        // Migrate known fields that might exist
                        if let Some(obj) = json_value.as_object() {
                            // Migrate simple boolean fields
                            if let Some(exp) = obj.get("is_experimental").and_then(|v| v.as_bool()) {
                                migrated_config.is_experimental = exp;
                            }
                            if let Some(auto_check) = obj.get("auto_check_updates").and_then(|v| v.as_bool()) {
                                migrated_config.auto_check_updates = auto_check;
                            }
                            if let Some(discord) = obj.get("enable_discord_presence").and_then(|v| v.as_bool()) {
                                migrated_config.enable_discord_presence = discord;
                            }
                            if let Some(beta) = obj.get("check_beta_channel").and_then(|v| v.as_bool()) {
                                migrated_config.check_beta_channel = beta;
                            }
                            if let Some(logs) = obj.get("open_logs_after_starting").and_then(|v| v.as_bool()) {
                                migrated_config.open_logs_after_starting = logs;
                            }
                            if let Some(hide) = obj.get("hide_on_process_start").and_then(|v| v.as_bool()) {
                                migrated_config.hide_on_process_start = hide;
                            }
                            if let Some(tray) = obj.get("close_to_tray").and_then(|v| v.as_bool()) {
                                migrated_config.close_to_tray = tray;
                            }
                            if let Some(analytics) = obj.get("enable_analytics").and_then(|v| v.as_bool()) {
                                migrated_config.enable_analytics = analytics;
                            }
                            if let Some(browser_login) = obj.get("use_browser_based_login").and_then(|v| v.as_bool()) {
                                migrated_config.use_browser_based_login = browser_login;
                            }
                            if let Some(cache_natives) = obj.get("cache_natives_extraction").and_then(|v| v.as_bool()) {
                                migrated_config.cache_natives_extraction = cache_natives;
                            }

                            // Migrate numeric fields
                            if let Some(downloads) = obj.get("concurrent_downloads").and_then(|v| v.as_u64()) {
                                if downloads > 0 && downloads <= 20 { // Reasonable bounds
                                    migrated_config.concurrent_downloads = downloads as usize;
                                }
                            }
                            if let Some(io_limit) = obj.get("concurrent_io_limit").and_then(|v| v.as_u64()) {
                                if io_limit > 0 && io_limit <= 50 { // Reasonable bounds
                                    migrated_config.concurrent_io_limit = io_limit as usize;
                                }
                            }

                            // Migrate string fields
                            if let Some(grouping) = obj.get("profile_grouping_criterion").and_then(|v| v.as_str()) {
                                // Validate known values and migrate "none" to "group"
                                match grouping {
                                    "loader" | "game_version" | "group" => {
                                        migrated_config.profile_grouping_criterion = Some(grouping.to_string());
                                    }
                                    "none" => {
                                        warn!("Migrating legacy 'none' grouping to 'group'");
                                        migrated_config.profile_grouping_criterion = Some("group".to_string());
                                    }
                                    _ => {
                                        warn!("Unknown grouping criterion '{}', using default", grouping);
                                    }
                                }
                            }

                            // Migrate UUID fields (with validation)
                            if let Some(profile_str) = obj.get("last_played_profile").and_then(|v| v.as_str()) {
                                if let Ok(uuid) = Uuid::parse_str(profile_str) {
                                    migrated_config.last_played_profile = Some(uuid);
                                }
                            }

                            // Migrate custom game directory
                            if let Some(custom_dir_str) = obj.get("custom_game_directory").and_then(|v| v.as_str()) {
                                migrated_config.custom_game_directory = Some(PathBuf::from(custom_dir_str));
                            }
                        }

                        info!("Migration completed, saving migrated configuration");
                        let mut config = self.config.write().await;
                        *config = migrated_config.clone();
                        CLOSE_TO_TRAY.store(migrated_config.close_to_tray, Ordering::Relaxed);
                        api_base::set_dev_server(migrated_config.dev_server.as_deref());
                        drop(config); // Release lock before save

                        // Save the migrated config
                        self.save_config().await?;

                        // Update cache
                        update_custom_game_dir(migrated_config.custom_game_directory);
                    }
                    Err(json_err) => {
                        error!("Config file is not valid JSON: {}", json_err);
                        warn!("Config file is corrupted, creating backup and using defaults");

                        // Create backup of corrupted file
                        let backup_path = self.config_path.with_extension("json.corrupted");
                        if let Err(backup_err) = fs::copy(&self.config_path, &backup_path).await {
                            error!("Failed to backup corrupted config: {}", backup_err);
                        } else {
                            info!("Backed up corrupted config to: {:?}", backup_path);
                        }

                        // Use default config and save it
                        self.save_config().await?;
                    }
                }
            }
        }

        Ok(())
    }

    pub async fn save_config(&self) -> Result<()> {
        let _guard = self.save_lock.lock().await;
        debug!("Acquired save lock, proceeding to save config...");

        // Ensure directory exists
        if let Some(parent_dir) = self.config_path.parent() {
            if !parent_dir.exists() {
                fs::create_dir_all(parent_dir).await.map_err(AppError::file_access(parent_dir))?;
            }
        }

        let config = self.config.read().await;
        let config_data = serde_json::to_string_pretty(&*config)?;

        fs::write(&self.config_path, config_data).await.map_err(AppError::file_access(&self.config_path))?;
        info!(
            "Successfully saved launcher configuration to: {:?}",
            self.config_path
        );

        Ok(())
    }

    // Public methods for accessing and modifying configuration

    pub async fn get_config(&self) -> LauncherConfig {
        self.config.read().await.clone()
    }

    pub async fn set_experimental_mode(&self, is_experimental: bool) -> Result<()> {
        let config = LauncherConfig { is_experimental, ..self.get_config().await };
        self.set_config(config).await
    }

    pub async fn is_experimental_mode(&self) -> bool {
        self.config.read().await.is_experimental
    }

    #[allow(deprecated)]
    pub async fn set_config(&self, mut new_config: LauncherConfig) -> Result<()> {
        new_config.dev_server = new_config.dev_server.as_deref().and_then(api_base::normalize_dev_server);
        crate::utils::streaming_detect::set_watching(new_config.streamer_mode == StreamerMode::Auto);
        let should_save = {
            let mut config = self.config.write().await;
            let current = &*config;
            if !differs_ignoring_version(current, &new_config) {
                debug!("No config changes detected, skipping save");
                false
            } else {
                // Preserve version during replacement
                let version = config.version;

                // Log changes
                if current.is_experimental != new_config.is_experimental {
                    info!(
                        "Changing experimental mode: {} -> {}",
                        current.is_experimental, new_config.is_experimental
                    );
                    crate::feature_flags::check_in_background();
                }
                if current.dev_server != new_config.dev_server {
                    info!("Changing dev server: {:?} -> {:?}", current.dev_server, new_config.dev_server);
                    api_base::set_dev_server(new_config.dev_server.as_deref());
                    crate::feature_flags::check_in_background();
                }
                if current.auto_check_updates != new_config.auto_check_updates {
                    info!(
                        "Changing auto check updates: {} -> {}",
                        current.auto_check_updates, new_config.auto_check_updates
                    );
                }
                if current.concurrent_downloads != new_config.concurrent_downloads {
                    info!(
                        "Changing concurrent downloads: {} -> {}",
                        current.concurrent_downloads, new_config.concurrent_downloads
                    );
                }
                if current.enable_discord_presence != new_config.enable_discord_presence {
                    info!(
                        "Changing Discord Rich Presence: {} -> {}",
                        current.enable_discord_presence, new_config.enable_discord_presence
                    );
                }
                if current.check_beta_channel != new_config.check_beta_channel {
                    info!(
                        "Changing beta channel check: {} -> {}",
                        current.check_beta_channel, new_config.check_beta_channel
                    );

                    let mut props = std::collections::HashMap::new();
                    props.insert("enabled".to_string(), serde_json::Value::Bool(new_config.check_beta_channel));
                    crate::commands::analytics_command::track_event("beta_update_toggled", props);
                }
                if current.clips.enabled != new_config.clips.enabled {
                    crate::commands::analytics_command::track(
                        "clips_toggled",
                        serde_json::json!({ "enabled": new_config.clips.enabled }),
                    );
                }
                if current.profile_grouping_criterion != new_config.profile_grouping_criterion {
                    info!(
                        "Changing profile grouping criterion: {:?} -> {:?}",
                        current.profile_grouping_criterion, new_config.profile_grouping_criterion
                    );
                }
                if current.open_logs_after_starting != new_config.open_logs_after_starting {
                    info!(
                        "Changing open logs after starting: {} -> {}",
                        current.open_logs_after_starting, new_config.open_logs_after_starting
                    );
                }
                if current.concurrent_io_limit != new_config.concurrent_io_limit {
                    info!(
                        "Changing concurrent IO limit: {} -> {}",
                        current.concurrent_io_limit, new_config.concurrent_io_limit
                    );
                }
                if current.last_played_profile != new_config.last_played_profile {
                    info!(
                        "Changing last played profile: {:?} -> {:?}",
                        current.last_played_profile, new_config.last_played_profile
                    );
                }
                if current.hooks != new_config.hooks {
                    info!(
                        "Changing hooks: {:?} -> {:?}",
                        current.hooks, new_config.hooks
                    );
                }
                if current.hide_on_process_start != new_config.hide_on_process_start {
                    info!(
                        "Changing hide on process start: {} -> {}",
                        current.hide_on_process_start, new_config.hide_on_process_start
                    );
                }
                if current.close_to_tray != new_config.close_to_tray {
                    info!(
                        "Changing close to tray: {} -> {}",
                        current.close_to_tray, new_config.close_to_tray
                    );
                }
                #[cfg(desktop)]
                if current.global_memory_settings.min != new_config.global_memory_settings.min
                    || current.global_memory_settings.max != new_config.global_memory_settings.max {
                    info!(
                        "Changing global memory settings: {}MB-{}MB -> {}MB-{}MB",
                        current.global_memory_settings.min, current.global_memory_settings.max,
                        new_config.global_memory_settings.min, new_config.global_memory_settings.max
                    );
                }
                if current.use_global_jvm_args != new_config.use_global_jvm_args
                    || current.global_jvm_args != new_config.global_jvm_args
                {
                    info!(
                        "Changing global JVM args: {} {:?} -> {} {:?}",
                        current.use_global_jvm_args, current.global_jvm_args,
                        new_config.use_global_jvm_args, new_config.global_jvm_args
                    );
                }
                if current.custom_game_directory != new_config.custom_game_directory {
                    info!(
                        "Changing custom game directory: {:?} -> {:?}",
                        current.custom_game_directory, new_config.custom_game_directory
                    );
                }
                if current.enable_analytics != new_config.enable_analytics {
                    info!(
                        "Changing analytics: {} -> {}",
                        current.enable_analytics, new_config.enable_analytics
                    );
                }
                if current.use_browser_based_login != new_config.use_browser_based_login {
                    info!(
                        "Changing use browser based login: {} -> {}",
                        current.use_browser_based_login, new_config.use_browser_based_login
                    );
                }

                CLOSE_TO_TRAY.store(new_config.close_to_tray, Ordering::Relaxed);
                // Update config while preserving version
                *config = LauncherConfig {
                    version,
                    is_experimental: new_config.is_experimental,
                    dev_server: new_config.dev_server.clone(),
                    auto_check_updates: new_config.auto_check_updates,
                    concurrent_downloads: new_config.concurrent_downloads,
                    enable_discord_presence: new_config.enable_discord_presence,
                    check_beta_channel: new_config.check_beta_channel,
                    profile_grouping_criterion: new_config.profile_grouping_criterion.clone(),
                    open_logs_after_starting: new_config.open_logs_after_starting,
                    concurrent_io_limit: new_config.concurrent_io_limit,
                    last_played_profile: new_config.last_played_profile,
                    hooks: new_config.hooks,
                    hide_on_process_start: new_config.hide_on_process_start,
                    close_to_tray: new_config.close_to_tray,
                    sandbox: new_config.sandbox.clone(),
                    #[cfg(desktop)]
                    global_memory_settings: new_config.global_memory_settings,
                    global_custom_jvm_args: None,
                    use_global_jvm_args: new_config.use_global_jvm_args,
                    global_jvm_args: new_config.global_jvm_args.clone(),
                    custom_game_directory: new_config.custom_game_directory.clone(),
                    enable_analytics: new_config.enable_analytics,
                    use_browser_based_login: new_config.use_browser_based_login,
                    cache_natives_extraction: new_config.cache_natives_extraction,
                    referral_state: new_config.referral_state.clone(),
                    pack_rollout_override: new_config.pack_rollout_override.clone(),
                    clips: {
                        let mut clips = new_config.clips.clone();
                        clips.normalize();
                        clips
                    },
                    log_level: new_config.log_level,
                    streamer_mode: new_config.streamer_mode,
                    voice: new_config.voice.clone(),
                };

                true
            }
        };

        // Save the updated config if needed
        if should_save {
            self.save_config().await?;
            apply_log_level(new_config.log_level);

            // Update cache
            update_custom_game_dir(new_config.custom_game_directory.clone());

            // Update Discord status if it changed
            #[cfg(desktop)]
            if let Ok(state) = crate::state::State::get().await {
                // Check if Discord status changed
                let discord_enabled = new_config.enable_discord_presence;
                if let Err(e) = state.discord_manager.set_enabled(discord_enabled).await {
                    warn!(
                        "Error updating Discord after config change: {}, continuing anyway",
                        e
                    );
                }
            }
        }

        Ok(())
    }
}

#[async_trait]
impl PostInitializationHandler for ConfigManager {
    async fn on_state_ready(&self, _app_handle: Arc<tauri::AppHandle>) -> Result<()> {
        trace!("ConfigManager: on_state_ready called. Loading configuration...");
        self.load_config_internal().await?;
        apply_log_level(self.config.read().await.log_level);
        trace!("ConfigManager: Successfully loaded configuration in on_state_ready.");
        Ok(())
    }
}

fn apply_log_level(level: LogLevel) {
    if let Some(env_level) = crate::logging::env_log_level() {
        if env_level != log::LevelFilter::from(level) {
            debug!(
                "Config log level {:?} ignored, NRC_LOG_LEVEL={} is set",
                level, env_level
            );
        }
        return;
    }
    crate::logging::set_log_level(level.into());
}

static CLOSE_TO_TRAY: AtomicBool = AtomicBool::new(false);

pub fn closes_to_tray() -> bool {
    CLOSE_TO_TRAY.load(Ordering::Relaxed)
}

pub fn differs_ignoring_version(current: &LauncherConfig, next: &LauncherConfig) -> bool {
    let mut candidate = next.clone();
    candidate.version = current.version;
    candidate.clips.normalize();

    let mut baseline = current.clone();
    baseline.clips.normalize();

    baseline != candidate
}

