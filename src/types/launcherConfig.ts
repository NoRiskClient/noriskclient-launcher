// This file is auto-generated from the Rust sources. Do not edit manually.
// Corresponding Rust file: src-tauri/src/state/config_state.rs

import type { StreamerModeSetting } from "../lib/streamer-mode";

export interface Hooks {
  pre_launch: string | null; // Option<String>
  wrapper: string | null; // Option<String>
  post_exit: string | null; // Option<String>
}

export interface MemorySettings {
  min: number; // u32
  max: number; // u32
}

/** Referral tracking state - keeps code even after redemption for tracing */
export interface ReferralState {
  /** The download UUID from the installer filename */
  code: string;
  /** Whether the code has been successfully reported to backend */
  redeemed: boolean;
  /** Timestamp when the code was redeemed (seconds since epoch) */
  redeemed_at: number | null;
  /** Account UUID that redeemed the code */
  redeemed_by_account: string | null;
}

export type ClipEncoder = "auto" | "nvenc" | "amf" | "quick_sync" | "video_toolbox" | "software";

export type AudioSourceChoice = 'system' | 'game_only' | 'both';

export interface AudioDeviceInfo {
  id: string;
  name: string;
  is_default: boolean;
}

export type ClipCodec = "h264" | "h265" | "av1";

export type QualityPreset = "low" | "standard" | "high" | "custom";

export interface EncoderCapability {
  codec: ClipCodec;
  encoder: ClipEncoder;
  available: boolean;
  hardware: boolean;
  detail: string | null;
  driver_too_old?: boolean;
}

export interface QualitySpec {
  width: number;
  height: number;
  fps: number;
  bitrateKbps: number;
}

export const QUALITY_PRESETS: Record<Exclude<QualityPreset, "custom">, QualitySpec> = {
  low: { width: 640, height: 360, fps: 24, bitrateKbps: 2_000 },
  standard: { width: 1280, height: 720, fps: 60, bitrateKbps: 7_000 },
  high: { width: 1920, height: 1080, fps: 60, bitrateKbps: 12_000 },
};

export const CUSTOM_RESOLUTIONS: ReadonlyArray<{ width: number; height: number; label: string }> = [
  { width: 640, height: 360, label: "360p" },
  { width: 854, height: 480, label: "480p" },
  { width: 1280, height: 720, label: "720p" },
  { width: 1920, height: 1080, label: "1080p" },
  { width: 2560, height: 1440, label: "1440p" },
  { width: 3840, height: 2160, label: "4K" },
];
export const CUSTOM_FPS: readonly number[] = [24, 30, 60, 120, 144, 240];
export const CUSTOM_BITRATES_KBPS: readonly number[] = [
  3_000, 5_000, 7_000, 10_000, 15_000, 20_000, 25_000, 30_000, 50_000, 70_000, 100_000,
];

export interface ClipConfig {
  enabled: boolean;
  quality: QualityPreset | null;
  width: number;
  height: number;
  fps: number;
  bitrate_kbps: number;
  codec: ClipCodec;
  encoder: ClipEncoder;
  capture_audio: boolean;
  audio_source: AudioSourceChoice;
  audio_device_id: string | null;
  game_volume: number;
  other_volume: number;
  capture_microphone: boolean;
  microphone_device_id: string | null;
  microphone_volume: number;
  microphone_denoise: boolean;
  microphone_mono: boolean;
  excluded_audio_executable: string | null;
  output_dir: string | null;
  max_storage_gb: number;
  pre_roll_seconds: number;
  post_roll_seconds: number;
  hotkey_save: string;
  hotkey_toggle: string;
  other_game: OtherGame | null;
  other_screen: OtherScreen | null;
}

export interface OtherGame {
  executable: string;
  name: string;
}

export interface OtherScreen {
  device: string;
  name: string;
}

export type CaptureRuntimeState =
  | { state: "ready" }
  | { state: "missing" }
  | { state: "downloading"; downloaded: number; total: number | null }
  | { state: "failed"; message: string };

export type CaptureMethod = "graphics hook" | "window capture" | "screen capture" | "screencapturekit" | "unknown";

export interface CaptureStatus {
  running: boolean;
  runtime: CaptureRuntimeState;
  state:
    | "idle"
    | "attaching"
    | "buffering"
    | "paused"
    | "blocked_fullscreen_exclusive"
    | "failed";
  blocked_by_fullscreen: boolean;
  engine_version: string | null;
  adapter: string | null;
  available_encoders: ClipEncoder[];
  capabilities: EncoderCapability[];
  active_codec: ClipCodec | null;
  active_encoder: ClipEncoder | null;
  capture_method: CaptureMethod | null;
  capture_fps: number;
  dropped_frames: number;
  retry_in_seconds: number | null;
  last_error: { code: string; message: string; recoverable: boolean } | null;
  audio_devices: AudioDeviceInfo[];
  microphones: AudioDeviceInfo[];
  supports_game_only_audio: boolean;
}

export type SandboxMode = "never" | "always" | "unknown_mods";

export const SANDBOX_MODES: SandboxMode[] = ["never", "unknown_mods", "always"];

export interface SandboxSettings {
  mode: SandboxMode;
  allow_network: boolean;
  allow_downloads: boolean;
  allow_documents: boolean;
  extra_paths: string[];
}

export type SandboxOverrides = { [K in keyof SandboxSettings]?: SandboxSettings[K] | null };

export const DEFAULT_SANDBOX_SETTINGS: SandboxSettings = {
  mode: "never",
  allow_network: true,
  allow_downloads: true,
  allow_documents: false,
  extra_paths: [],
};

export interface LauncherConfig {
  version: number; // u32
  is_experimental: boolean;
  dev_server: string | null; // dev server host, replaces staging in experimental mode
  auto_check_updates: boolean;
  concurrent_downloads: number; // usize
  enable_discord_presence: boolean;
  check_beta_channel: boolean; // Added from Rust struct
  profile_grouping_criterion: string | null; // Option<String>
  open_logs_after_starting: boolean;
  concurrent_io_limit: number; // usize
  hooks: Hooks;
  hide_on_process_start: boolean;
  close_to_tray: boolean;
  sandbox: SandboxSettings;
  global_memory_settings: MemorySettings;
  use_global_jvm_args: boolean;
  global_jvm_args: string;
  custom_game_directory: string | null; // Option<PathBuf>
  enable_analytics: boolean;
  use_browser_based_login: boolean;
  cache_natives_extraction: boolean;
  referral_state: ReferralState | null; // Referral tracking state
  last_played_profile: string | null; // Option<Uuid>
  pack_rollout_override: "auto" | "off" | "on";
  clips: ClipConfig;
  log_level: LogLevel;
  streamer_mode: StreamerModeSetting;
  voice: VoiceConfig;
}

export interface VoiceConfig {
  input_device: string | null;
  output_device: string | null;
  input_volume: number;
  output_volume: number;
  noise_suppression: boolean;
  threshold_db: number;
  sound_volume: number;
}

export type LogLevel = "error" | "warn" | "info" | "debug" | "trace";
export const LOG_LEVELS: LogLevel[] = ["error", "warn", "info", "debug", "trace"];

export interface ReferralInfo {
  /** Display name of the referrer (username, creator name, etc.) */
  referrerName: string;
  /** Optional avatar/profile picture URL */
  referrerAvatar: string | null;
  /** Whether the referral code is still valid */
  valid: boolean;
  /** Type of referral: "friend", "affiliate", "creator", "partner", etc. */
  referralType: string | null;
  /** Translation key for the banner message (e.g., "referral.invited_by_friend") */
  translationKey: string | null;
  /** Fallback message if translation not found */
  fallbackMessage: string | null;
  /** Optional custom message from the referrer/backend */
  customMessage: string | null;
  /** Optional reward description (e.g., "Du erhältst 100 Coins!") */
  rewardText: string | null;
} 