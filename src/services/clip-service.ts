import { invoke } from "@tauri-apps/api/core";
import { emit, listen, TauriEvent } from "@tauri-apps/api/event";
import { Window } from "@tauri-apps/api/window";
import type { CaptureRuntimeState, CaptureStatus, EncoderCapability } from "../types/launcherConfig";

export function runtimeDownloadPercent(runtime: CaptureRuntimeState): number {
  if (runtime.state !== "downloading" || !runtime.total) return 0;
  return Math.min(100, Math.round((runtime.downloaded / runtime.total) * 100));
}

export async function applyClipSettings(restart = false): Promise<string[]> {
  return invoke<string[]>("capture_apply_settings", { restart });
}

export async function releaseHotkeys(): Promise<void> {
  return invoke("capture_release_hotkeys");
}

export async function getCaptureStatus(): Promise<CaptureStatus> {
  return invoke<CaptureStatus>("capture_status");
}

export async function getEncoderCapabilities(): Promise<EncoderCapability[]> {
  return invoke<EncoderCapability[]>("capture_encoder_capabilities");
}

export interface ClipEntry {
  path: string;
  name: string;
  sizeBytes: number;
  createdAt: number;
  durationSeconds: number | null;
  game: string | null;
  server: string | null;
  thumbnail: string | null;
  favourite: boolean;
}

export interface ClipStorageUsage {
  usedBytes: number;
  limitBytes: number;
  clipCount: number;
}

export async function listClips(): Promise<ClipEntry[]> {
  return invoke<ClipEntry[]>("clip_list");
}

export async function getClipStorageUsage(): Promise<ClipStorageUsage> {
  return invoke<ClipStorageUsage>("clip_storage_usage");
}

export async function deleteClip(path: string): Promise<void> {
  return invoke("clip_delete", { path });
}

export async function revealClip(path: string): Promise<void> {
  return invoke("clip_reveal", { path });
}

export async function openClipFolder(): Promise<void> {
  return invoke("clip_open_folder");
}

export async function openClipEditor(path: string, name: string): Promise<void> {
  return invoke("clip_open_editor", { path, name });
}

export interface EditorClip {
  path: string;
  name: string;
}

export async function getEditorClip(): Promise<EditorClip | null> {
  return invoke<EditorClip | null>("clip_editor_current");
}

export async function closeClipEditor(): Promise<void> {
  return invoke("clip_editor_close");
}

const EDITOR_STAYED = "clip_editor_stayed";

export async function closeClipEditorThen(next: () => void): Promise<void> {
  const editor = await Window.getByLabel("clip_editor");
  if (!editor) {
    next();
    return;
  }
  const stopWaiting = () => {
    void closed.then((stop) => stop());
    void stayed.then((stop) => stop());
  };
  const closed = editor.once(TauriEvent.WINDOW_DESTROYED, () => {
    stopWaiting();
    next();
  });
  const stayed = listen(EDITOR_STAYED, stopWaiting);
  await Promise.all([closed, stayed]);
  await editor.setFocus().catch(() => {});
  await editor.close();
}

export function reportClipEditorStayed(): void {
  void emit(EDITOR_STAYED);
}

export interface OpenApp {
  pid: number;
  executable: string;
  name: string;
}

export async function saveClipThumbnail(path: string, jpeg: Uint8Array): Promise<string> {
  return invoke<string>("clip_save_thumbnail", { path, jpeg: Array.from(jpeg) });
}

export interface PreviewTrack {
  stream: number;
  label: string;
  path: string;
  adjustable?: boolean;
  peaks?: number[];
}

export interface AudioPreview {
  source: string;
  tracks: PreviewTrack[];
}

export async function prepareClipPreview(path: string, waveformOnly = false): Promise<void> {
  return invoke("clip_prepare_preview", { path, waveformOnly });
}

export interface ExportProgress {
  source: string;
  destination: string | null;
  done: number;
  total: number;
}

export interface ExportedClip {
  path: string;
  source: string;
  width: number;
  height: number;
  duration_seconds: number;
  size_bytes: number;
}

export type ClipShape = "original" | "vertical" | "square" | "wide";

export type ClipCorner =
  | "top_left"
  | "top_right"
  | "bottom_left"
  | "bottom_right"
  | "top"
  | "right"
  | "bottom"
  | "left";

export interface ClipOverlayBounds {
  left: number;
  top: number;
  width: number;
  height: number;
  startSeconds: number;
  endSeconds: number;
}

export interface ClipBlurOverlay extends ClipOverlayBounds {
  kind: "blur";
  strength: number;
}

export interface ClipBoxOverlay extends ClipOverlayBounds {
  kind: "box";
  colour: number;
}

export interface ClipArrowOverlay extends ClipOverlayBounds {
  kind: "arrow";
  colour: number;
  thickness: number;
  towards: ClipCorner;
}

export type ClipTextAlign = "left" | "center" | "right";

export type ClipTextVertical = "top" | "center" | "bottom";

export type ClipTextStyle =
  | "plain"
  | "outline"
  | "shadow"
  | "box"
  | "label"
  | "neon"
  | "pixel"
  | "block"
  | "gradient"
  | "caption"
  | "hand"
  | "retro";

export interface ClipEmoji {
  text: string;
  image: string;
}

export interface ClipTextOverlay extends ClipOverlayBounds {
  kind: "text";
  content: string;
  size: number;
  colour: number;
  align: ClipTextAlign;
  vertical: ClipTextVertical;
  style?: ClipTextStyle;
  emojis?: ClipEmoji[];
}

export interface ClipStickerOverlay extends ClipOverlayBounds {
  kind: "sticker";
  image: string;
}

export type ClipOverlay =
  | ClipBlurOverlay
  | ClipBoxOverlay
  | ClipArrowOverlay
  | ClipTextOverlay
  | ClipStickerOverlay;

export interface ClipFraming {
  shape: ClipShape;
  focusX: number;
  focusY: number;
  backdrop: boolean;
}

export interface ClipRender extends Partial<ClipFraming>, Partial<ClipCut> {
  overlays?: ClipOverlay[];
  zooms?: ClipZoom[];
  speeds?: ClipSpeed[];
  fadeInSeconds?: number;
  fadeOutSeconds?: number;
  transitions?: (ClipTransition & { atSeconds: number })[];
  effects?: ClipEffect[];
  bitrateKbps?: number | null;
  maxBytes?: number | null;
  keepTracks?: boolean;
  music?: ClipSong | null;
}

export interface ClipSong {
  file: string;
  fromSeconds: number;
  volume: number;
  fadeSeconds: number;
}

export async function exportVertical(path: string, edit?: ClipRender): Promise<string> {
  return invoke<string>("clip_export_vertical", { path, edit: edit ?? null });
}

export interface ExportedGif {
  path: string;
  source: string;
  width: number;
  height: number;
  frames: number;
  durationSeconds: number;
  sizeBytes: number;
  truncated: boolean;
}

export async function exportGif(path: string, edit?: ClipRender): Promise<string> {
  return invoke<string>("clip_export_gif", { path, edit: edit ?? null });
}

export interface CancelledExport {
  source: string;
  destination: string;
}

export async function cancelExport(destination: string): Promise<void> {
  return invoke("clip_cancel_export", { destination });
}

export async function listOpenApps(): Promise<OpenApp[]> {
  return invoke<OpenApp[]>("clip_open_apps");
}

export interface ScreenInfo {
  device: string;
  width: number;
  height: number;
  primary: boolean;
  label?: string;
}

export async function listScreens(): Promise<ScreenInfo[]> {
  return invoke<ScreenInfo[]>("clip_list_screens");
}

export async function setClipFavourite(path: string, favourite: boolean): Promise<void> {
  return invoke("clip_set_favourite", { path, favourite });
}

export async function renameClip(path: string, name: string): Promise<string> {
  return invoke<string>("clip_rename", { path, name });
}

export interface TrimmedClip {
  path: string;
  source: string;
  duration_seconds: number;
  size_bytes: number;
  start_seconds: number;
  end_seconds: number;
}

export interface ClipAudioTrack {
  label: string;
  stream: number;
  adjustable: boolean;
  peaks: number[];
}

export type ClipMarkerKind = "death" | "kill" | "advancement";

export interface ClipMarker {
  kind: ClipMarkerKind;
  atSeconds: number;
  label?: string | null;
}

export interface ClipDetails {
  durationSeconds: number;
  width: number;
  height: number;
  fps: number;
  peakStepMs: number;
  audioTracks: ClipAudioTrack[];
  server?: string | null;
  markers?: ClipMarker[];
}

const PEAK_STEP_MS = 20;

export function withHeardTracks(details: ClipDetails | null, tracks: PreviewTrack[]): ClipDetails {
  return {
    durationSeconds: 0,
    width: 0,
    height: 0,
    fps: 0,
    peakStepMs: PEAK_STEP_MS,
    ...details,
    audioTracks: tracks.map(({ label, stream, adjustable, peaks }) => ({
      label,
      stream,
      adjustable: adjustable ?? false,
      peaks: peaks ?? [],
    })),
  };
}

export async function loadClipDraft(path: string): Promise<unknown> {
  return invoke<unknown>("clip_draft_load", { path });
}

export async function saveClipDraft(path: string, draft: unknown): Promise<void> {
  return invoke("clip_draft_save", { path, draft });
}

export async function forgetClipDraft(path: string): Promise<void> {
  return invoke("clip_draft_forget", { path });
}

export type ClipMediaKind = "song" | "picture";

export interface ClipMediaFile {
  file: string;
  label: string;
  path: string;
  size?: [number, number];
  motion?: ClipMotion;
}

export interface ClipMotion {
  columns: number;
  width: number;
  height: number;
  delays: number[];
}

export type FoundClipMedia = Pick<ClipMediaFile, "path" | "motion">;

export async function pickClipMedia(kind: ClipMediaKind, filter: string): Promise<ClipMediaFile | null> {
  return invoke<ClipMediaFile | null>("clip_media_pick", { kind, filter });
}

export async function addClipSticker(name: string): Promise<ClipMediaFile> {
  return invoke<ClipMediaFile>("clip_media_sticker", { name });
}

export async function keepClipEmoji(picture: string): Promise<string> {
  return invoke<string>("clip_media_emoji", { picture });
}

export async function findClipMedia(kind: ClipMediaKind, file: string): Promise<FoundClipMedia | null> {
  return invoke<FoundClipMedia | null>("clip_media_find", { kind, file });
}

export async function getClipDetails(path: string): Promise<ClipDetails | null> {
  return invoke<ClipDetails | null>("clip_details", { path });
}

export interface TrackLevel {
  stream: number;
  volume: number;
  offsetSeconds: number;
  startSeconds: number | null;
  endSeconds: number | null;
}

export interface Span {
  startSeconds: number;
  endSeconds: number;
}

export interface ClipZoom extends Span {
  factor: number;
  focusX: number;
  focusY: number;
}

export interface ClipSpeed extends Span {
  rate: number;
}

export type ClipTransitionKind = "crossfade" | "black" | "flash" | "slide" | "zoom";

export interface ClipTransition {
  kind: ClipTransitionKind;
  seconds: number;
}

export interface ClipRemoved extends Span {
  transition?: ClipTransition;
}

export type ClipEffectKind =
  | "shake"
  | "flash"
  | "mono"
  | "vivid"
  | "warm"
  | "cold"
  | "vignette"
  | "glitch"
  | "film";

export interface ClipEffect extends Span {
  kind: ClipEffectKind;
  strength: number;
}

export interface TrackCut extends Span {
  stream: number;
}

export interface ClipCut {
  startSeconds: number;
  endSeconds: number;
  levels?: TrackLevel[];
  videoStartSeconds?: number | null;
  videoEndSeconds?: number | null;
  removed?: Span[];
  blanked?: Span[];
  muted?: TrackCut[];
}

function cutArgs(cut: ClipCut) {
  return {
    startSeconds: cut.startSeconds,
    endSeconds: cut.endSeconds,
    videoStartSeconds: cut.videoStartSeconds ?? null,
    videoEndSeconds: cut.videoEndSeconds ?? null,
    levels: cut.levels,
  };
}

export async function trimClip(
  path: string,
  startSeconds: number,
  endSeconds: number,
  levels?: TrackLevel[],
  videoStartSeconds?: number | null,
  videoEndSeconds?: number | null,
): Promise<string> {
  return invoke<string>("clip_trim", {
    path,
    ...cutArgs({ startSeconds, endSeconds, levels, videoStartSeconds, videoEndSeconds }),
  });
}

export type CapturePermission = "screen_recording" | "microphone" | "input_monitoring";
export type CapturePermissions = Record<CapturePermission, boolean> & {
  microphone_denied: boolean;
  microphone_required: boolean;
};

export async function getCapturePermissions(request?: CapturePermission): Promise<CapturePermissions | null> {
  return invoke("capture_permissions", { request: request ?? null });
}

export async function openCapturePermissionSettings(permission: CapturePermission): Promise<void> {
  return invoke("capture_open_permission_settings", { permission });
}

export async function resetCapturePermissions(): Promise<void> {
  return invoke("capture_reset_permissions");
}

export function errorKey(code: string): string {
  return code
    .split("_")
    .map((word) => word.charAt(0).toUpperCase() + word.slice(1))
    .join("");
}

export function samePath(a: string, b: string): boolean {
  const flatten = (path: string) => path.replace(/\\/g, "/").toLowerCase();
  return flatten(a) === flatten(b);
}
