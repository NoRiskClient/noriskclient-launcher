use std::path::PathBuf;

use serde::{Deserialize, Serialize};

pub const PROTOCOL_VERSION: u32 = 6;

pub const LINUX_APP_ID: &str = "gg.norisk.NoRiskClientLauncherV3";

const FRAME_SHM_PREFIX: &str = "/norisk-capture-";

pub fn frame_shm_name(pid: u32) -> String {
    format!("{FRAME_SHM_PREFIX}{pid}")
}

pub fn frame_shm_template() -> String {
    format!("{FRAME_SHM_PREFIX}{{pid}}")
}

pub fn pipe_name(session_id: &str) -> String {
    format!(r"\\.\pipe\norisk-capture-{session_id}")
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum LauncherToCapture {
    Configure(CaptureConfig),
    AttachWindow { pid: u32 },
    AttachScreen { device: String },
    DetachWindow,
    SaveClip(SaveClipRequest),
    TrimClip(TrimClipRequest),
    ExportVertical(ExportVerticalRequest),
    ExportGif(ExportGifRequest),
    CancelExport { destination: PathBuf },
    PrepareAudioPreview(AudioPreviewRequest),
    SetBufferEnabled { enabled: bool },
    Ping { seq: u64 },
    Shutdown,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CaptureConfig {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub bitrate_kbps: u32,
    pub buffer_seconds: u32,
    pub gop_seconds: f32,
    #[serde(default)]
    pub codec: ClipCodec,
    pub encoder: EncoderPreference,
    pub capture_audio: bool,
    #[serde(default)]
    pub audio_source: AudioSourceChoice,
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
    pub output_dir: PathBuf,
}

fn default_volume() -> u32 {
    100
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AudioDeviceInfo {
    pub id: String,
    pub name: String,
    pub is_default: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AudioSourceChoice {
    #[default]
    System,
    GameOnly,
    Both,
}

impl Default for CaptureConfig {
    fn default() -> Self {
        Self {
            width: 1920,
            height: 1080,
            fps: 60,
            bitrate_kbps: 20_000,
            buffer_seconds: 30,
            gop_seconds: 2.0,
            codec: ClipCodec::H264,
            encoder: EncoderPreference::Auto,
            capture_audio: true,
            audio_source: AudioSourceChoice::System,
            audio_device_id: None,
            game_volume: default_volume(),
            other_volume: default_volume(),
            capture_microphone: false,
            microphone_device_id: None,
            microphone_volume: default_volume(),
            microphone_denoise: false,
            microphone_mono: false,
            excluded_audio_executable: None,
            output_dir: PathBuf::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EncoderPreference {
    Auto,
    Nvenc,
    Amf,
    QuickSync,
    VideoToolbox,
    Software,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[derive(Default)]
pub enum ClipCodec {
    #[default]
    H264,
    H265,
    Av1,
}

impl ClipCodec {
    pub fn all() -> [ClipCodec; 3] {
        [ClipCodec::H264, ClipCodec::H265, ClipCodec::Av1]
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EncoderCapability {
    pub codec: ClipCodec,
    pub encoder: EncoderPreference,
    pub available: bool,
    pub hardware: bool,
    pub detail: Option<String>,
    #[serde(default)]
    pub driver_too_old: bool,
}

pub fn settle_nvidia_driver(capabilities: &mut [EncoderCapability]) {
    let is_nvenc = |c: &EncoderCapability| c.encoder == EncoderPreference::Nvenc;
    let too_old = capabilities.iter().filter(|c| is_nvenc(c)).all(|c| c.driver_too_old);
    for capability in capabilities.iter_mut().filter(|c| is_nvenc(c)) {
        capability.driver_too_old = too_old;
        if too_old {
            capability.detail =
                Some("the NVIDIA driver is too old for NVENC; version 570 or newer is needed".into());
        }
    }
}

impl EncoderPreference {
    pub fn resolve(self, available: &[EncoderPreference]) -> Option<EncoderPreference> {
        match self {
            _ if available.is_empty() => None,
            EncoderPreference::Auto => available.first().copied(),
            explicit if available.contains(&explicit) => Some(explicit),
            _ => available.first().copied(),
        }
    }
}

pub fn select_encoder(
    codec: ClipCodec,
    preference: EncoderPreference,
    capabilities: &[EncoderCapability],
) -> Option<(ClipCodec, EncoderPreference)> {
    let mut codecs: Vec<ClipCodec> = Vec::new();
    for candidate in std::iter::once(codec)
        .chain(std::iter::once(ClipCodec::H264))
        .chain(ClipCodec::all())
    {
        if !codecs.contains(&candidate) {
            codecs.push(candidate);
        }
    }

    let passes: &[bool] = if preference == EncoderPreference::Software {
        &[false]
    } else {
        &[true, false]
    };

    for &hardware_only in passes {
        let order: Vec<ClipCodec> = if !hardware_only && preference != EncoderPreference::Software {
            std::iter::once(ClipCodec::H264)
                .chain(codecs.iter().copied().filter(|&c| c != ClipCodec::H264))
                .collect()
        } else {
            codecs.clone()
        };
        for &candidate in &order {
            let available: Vec<EncoderPreference> = capabilities
                .iter()
                .filter(|c| c.codec == candidate && c.available)
                .filter(|c| c.hardware || !hardware_only)
                .map(|c| c.encoder)
                .collect();

            if let Some(encoder) = preference.resolve(&available) {
                return Some((candidate, encoder));
            }
        }
    }

    None
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SaveClipRequest {
    pub pre_roll_seconds: u32,
    pub post_roll_seconds: u32,
    pub reason: ClipReason,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum ClipReason {
    Manual,
    Event(String),
}

impl ClipReason {
    pub fn slug(&self) -> String {
        match self {
            ClipReason::Manual => "clip".to_string(),
            ClipReason::Event(kind) => kind
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '_' })
                .collect(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum CaptureToLauncher {
    Ready(ReadyInfo),
    Status(StatusReport),
    ClipSaved(ClipManifest),
    ClipTrimmed(TrimmedClip),
    ClipExported(ExportedClip),
    GifExported(ExportedGif),
    ExportProgress(ExportProgress),
    ExportCancelled(CancelledExport),
    AudioPreviewReady(AudioPreview),
    Error(CaptureError),
    Pong { seq: u64 },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ReadyInfo {
    pub protocol_version: u32,
    pub engine_version: String,
    pub available_encoders: Vec<EncoderPreference>,
    #[serde(default)]
    pub capabilities: Vec<EncoderCapability>,
    pub adapter: String,
    #[serde(default)]
    pub audio_devices: Vec<AudioDeviceInfo>,
    #[serde(default)]
    pub microphones: Vec<AudioDeviceInfo>,
    #[serde(default)]
    pub supports_game_only_audio: bool,
    #[serde(default)]
    pub gpu_driver: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CaptureState {
    Idle,
    Attaching,
    Buffering,
    Paused,
    BlockedFullscreenExclusive,
    Failed,
}

impl CaptureState {
    pub fn can_save(&self) -> bool {
        matches!(self, CaptureState::Buffering)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CaptureMethod {
    #[serde(rename = "graphics hook")]
    GraphicsHook,
    #[serde(rename = "window capture")]
    WindowCapture,
    #[serde(rename = "screen capture")]
    ScreenCapture,
    #[serde(rename = "screencapturekit")]
    ScreenCaptureKit,
    #[serde(rename = "unknown", other)]
    Unknown,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct StatusReport {
    pub state: CaptureState,
    pub buffer_fill_seconds: f32,
    pub buffer_bytes: u64,
    pub capture_fps: f32,
    pub encode_fps: f32,
    pub dropped_frames: u64,
    #[serde(default)]
    pub dropped_before_keyframe: u64,
    pub encode_latency_ms_p99: f32,
    #[serde(default)]
    pub capture_method: Option<CaptureMethod>,
    #[serde(default)]
    pub retry_in_seconds: Option<u32>,
    #[serde(default)]
    pub active_codec: Option<ClipCodec>,
    #[serde(default)]
    pub active_encoder: Option<EncoderPreference>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ClipManifest {
    pub path: PathBuf,
    pub thumbnail: Option<PathBuf>,
    pub duration_seconds: f32,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub bitrate_kbps: u32,
    pub size_bytes: u64,
    pub reason: ClipReason,
    pub created_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended_at_ms: Option<i64>,
    #[serde(default)]
    pub audio_tracks: Vec<ClipAudioTrack>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ClipAudioTrack {
    pub label: String,
    pub stream: u32,
    pub adjustable: bool,
    pub peaks: Vec<u8>,
}

pub const PEAK_STEP_MS: u32 = 20;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CaptureError {
    pub code: ErrorCode,
    pub message: String,
    pub recoverable: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub destination: Option<PathBuf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    WindowNotFound,
    EncoderUnavailable,
    ScreenNotShared,
    GraphicsDevice,
    AudioDevice,
    ClipWrite,
    ClipTooLarge,
    MediaUnreadable,
    BufferEmpty,
    NotRecording,
    Paused,
    Internal,
    Protocol,
}

pub fn encode_line<T: Serialize>(message: &T) -> serde_json::Result<String> {
    let mut line = serde_json::to_string(message)?;
    line.push('\n');
    Ok(line)
}

pub fn decode_line<T: serde::de::DeserializeOwned>(line: &str) -> serde_json::Result<T> {
    serde_json::from_str(line.trim_end_matches(['\r', '\n']))
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TrimClipRequest {
    pub source: PathBuf,
    pub destination: PathBuf,
    pub start_seconds: f64,
    pub end_seconds: f64,
    #[serde(default)]
    pub video_start_seconds: Option<f64>,
    #[serde(default)]
    pub video_end_seconds: Option<f64>,
    #[serde(default)]
    pub levels: Vec<TrackLevel>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackLevel {
    pub stream: u32,
    pub volume: u32,
    #[serde(default)]
    pub offset_seconds: f64,
    #[serde(default)]
    pub start_seconds: Option<f64>,
    #[serde(default)]
    pub end_seconds: Option<f64>,
}

impl TrackLevel {
    pub fn gain(&self) -> f32 {
        self.volume.min(200) as f32 / 100.0
    }

    pub fn offset_ticks(&self, ticks_per_second: i64) -> i64 {
        if !self.offset_seconds.is_finite() {
            return 0;
        }
        (self.offset_seconds * ticks_per_second as f64) as i64
    }

    pub fn window_ticks(&self, ticks_per_second: i64, origin: i64) -> (Option<i64>, Option<i64>) {
        let at = |seconds: Option<f64>| {
            seconds
                .filter(|s| s.is_finite())
                .map(|s| ticks_at(origin, s, ticks_per_second))
        };
        (at(self.start_seconds), at(self.end_seconds))
    }

    pub fn has_window(&self) -> bool {
        let given = |seconds: Option<f64>| seconds.is_some_and(|s| s.is_finite());
        given(self.start_seconds) || given(self.end_seconds)
    }
}

pub fn ticks_at(origin: i64, seconds: f64, ticks_per_second: i64) -> i64 {
    origin.saturating_add((seconds * ticks_per_second as f64) as i64)
}

pub fn levels_change_anything(levels: &[TrackLevel]) -> bool {
    levels.iter().any(|level| {
        level.volume != 100
            || (level.offset_seconds.is_finite() && level.offset_seconds != 0.0)
            || level.has_window()
    })
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AudioPreviewRequest {
    pub source: PathBuf,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub waveform_only: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AudioPreview {
    pub source: PathBuf,
    pub tracks: Vec<PreviewTrack>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PreviewTrack {
    pub stream: u32,
    pub label: String,
    pub path: PathBuf,
    #[serde(default)]
    pub adjustable: bool,
    #[serde(default)]
    pub peaks: Vec<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum OverlayKind {
    Blur { strength: u32 },
    Box { colour: u32 },
    Arrow { colour: u32, thickness: u32, towards: Corner },
    Text {
        content: String,
        size: u32,
        colour: u32,
        #[serde(default)]
        align: TextAlign,
        #[serde(default)]
        vertical: TextVertical,
        #[serde(default)]
        style: TextStyle,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        emojis: Vec<Emoji>,
    },
    Sticker {
        image: PathBuf,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        motion: Option<Motion>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Emoji {
    pub text: String,
    pub image: PathBuf,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Motion {
    pub columns: u32,
    pub width: u32,
    pub height: u32,
    pub delays: Vec<u32>,
}

impl Motion {
    pub fn fits(&self, sheet: (u32, u32)) -> bool {
        let rows = (self.delays.len() as u64).div_ceil(u64::from(self.columns.max(1)));
        self.columns > 0
            && self.width > 0
            && self.height > 0
            && !self.delays.is_empty()
            && !self.delays.contains(&0)
            && u64::from(self.width) * u64::from(self.columns) <= u64::from(sheet.0)
            && u64::from(self.height) * rows <= u64::from(sheet.1)
    }

    pub fn frame_at(&self, seconds: f64) -> usize {
        let length: u64 = self.delays.iter().copied().map(u64::from).sum();
        if length == 0 {
            return 0;
        }
        let mut left = (seconds.max(0.0) * 1000.0).round() as u64 % length;
        for (frame, delay) in self.delays.iter().enumerate() {
            if left < u64::from(*delay) {
                return frame;
            }
            left -= u64::from(*delay);
        }
        0
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash, Default)]
#[serde(rename_all = "snake_case")]
pub enum TextStyle {
    #[default]
    Plain,
    Outline,
    Shadow,
    Box,
    Label,
    Neon,
    Pixel,
    Block,
    Gradient,
    Caption,
    Hand,
    Retro,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum TextAlign {
    Left,
    #[default]
    Center,
    Right,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum TextVertical {
    Top,
    #[default]
    Center,
    Bottom,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum Corner {
    TopLeft,
    TopRight,
    BottomLeft,
    #[default]
    BottomRight,
    Top,
    Right,
    Bottom,
    Left,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ClipOverlay {
    #[serde(flatten)]
    pub kind: OverlayKind,
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
    pub start_seconds: f64,
    pub end_seconds: f64,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "snake_case")]
pub enum ClipShape {
    #[default]
    Vertical,
    Square,
    Wide,
    Original,
}

impl ClipShape {
    pub fn ratio(self) -> Option<(i64, i64)> {
        match self {
            ClipShape::Vertical => Some((9, 16)),
            ClipShape::Square => Some((1, 1)),
            ClipShape::Wide => Some((21, 9)),
            ClipShape::Original => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct ExportVerticalRequest {
    pub source: PathBuf,
    pub destination: PathBuf,
    #[serde(default)]
    pub shape: ClipShape,
    #[serde(default)]
    pub focus_x: Option<f32>,
    #[serde(default)]
    pub focus_y: Option<f32>,
    #[serde(default)]
    pub backdrop: bool,
    #[serde(default)]
    pub overlays: Vec<ClipOverlay>,
    #[serde(default)]
    pub start_seconds: Option<f64>,
    #[serde(default)]
    pub end_seconds: Option<f64>,
    #[serde(default)]
    pub video_start_seconds: Option<f64>,
    #[serde(default)]
    pub video_end_seconds: Option<f64>,
    #[serde(default)]
    pub levels: Vec<TrackLevel>,
    #[serde(default)]
    pub removed: Vec<Span>,
    #[serde(default)]
    pub blanked: Vec<Span>,
    #[serde(default)]
    pub muted: Vec<TrackCut>,
    #[serde(default)]
    pub zooms: Vec<ZoomSpan>,
    #[serde(default)]
    pub speeds: Vec<SpeedSpan>,
    #[serde(default)]
    pub fade_in_seconds: f64,
    #[serde(default)]
    pub fade_out_seconds: f64,
    #[serde(default)]
    pub transitions: Vec<Transition>,
    #[serde(default)]
    pub effects: Vec<EffectSpan>,
    #[serde(default)]
    pub bitrate_kbps: Option<u32>,
    #[serde(default)]
    pub max_bytes: Option<u64>,
    #[serde(default)]
    pub faststart: bool,
    #[serde(default)]
    pub keep_tracks: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub music: Option<MusicTrack>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MusicTrack {
    pub path: PathBuf,
    pub from_seconds: f64,
    pub volume: u32,
    pub fade_seconds: f64,
}

impl MusicTrack {
    pub const MAX_VOLUME: u32 = 100;
    pub const MAX_FADE_SECONDS: f64 = 10.0;

    pub fn gain(&self) -> f32 {
        self.volume.min(Self::MAX_VOLUME) as f32 / 100.0
    }

    pub fn starts_at(&self) -> f64 {
        if self.from_seconds.is_finite() { self.from_seconds.max(0.0) } else { 0.0 }
    }

    pub fn fade(&self) -> f64 {
        if self.fade_seconds.is_finite() { self.fade_seconds.clamp(0.0, Self::MAX_FADE_SECONDS) } else { 0.0 }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Span {
    pub start_seconds: f64,
    pub end_seconds: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ZoomSpan {
    pub start_seconds: f64,
    pub end_seconds: f64,
    pub factor: f64,
    pub focus_x: f64,
    pub focus_y: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpeedSpan {
    pub start_seconds: f64,
    pub end_seconds: f64,
    pub rate: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TransitionKind {
    Crossfade,
    Black,
    Flash,
    Slide,
    Zoom,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Transition {
    pub at_seconds: f64,
    pub kind: TransitionKind,
    pub seconds: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EffectKind {
    Shake,
    Flash,
    Mono,
    Vivid,
    Warm,
    Cold,
    Vignette,
    Glitch,
    Film,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EffectSpan {
    pub start_seconds: f64,
    pub end_seconds: f64,
    pub kind: EffectKind,
    pub strength: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackCut {
    pub stream: u32,
    pub start_seconds: f64,
    pub end_seconds: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ExportProgress {
    pub source: PathBuf,
    #[serde(default)]
    pub destination: Option<PathBuf>,
    pub done: u32,
    pub total: u32,
}

impl ExportProgress {
    pub fn fraction(&self) -> f32 {
        if self.total == 0 {
            return 1.0;
        }
        (self.done as f32 / self.total as f32).clamp(0.0, 1.0)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CancelledExport {
    pub source: PathBuf,
    pub destination: PathBuf,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ExportedClip {
    pub path: PathBuf,
    pub source: PathBuf,
    pub width: u32,
    pub height: u32,
    pub duration_seconds: f64,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ExportGifRequest {
    pub source: PathBuf,
    pub destination: PathBuf,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edit: Option<Box<ExportVerticalRequest>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ExportedGif {
    pub path: PathBuf,
    pub source: PathBuf,
    pub width: u32,
    pub height: u32,
    pub frames: u32,
    pub duration_seconds: f64,
    pub size_bytes: u64,
    pub truncated: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TrimmedClip {
    pub path: PathBuf,
    pub source: PathBuf,
    pub duration_seconds: f64,
    pub size_bytes: u64,
    pub start_seconds: f64,
    pub end_seconds: f64,
}
