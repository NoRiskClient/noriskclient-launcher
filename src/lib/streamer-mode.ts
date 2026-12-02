export type StreamerModeSetting = "off" | "auto" | "always";

export const STREAMER_MODE_SETTINGS: StreamerModeSetting[] = ["off", "auto", "always"];

export const MASKED = "\u0000masked";

export const HIDDEN_USER = "…";

const USER_FOLDER = /^([a-z]:[\\/]users[\\/]|\/(?:users|home)\/)[^\\/]+/i;

export function isStreamerModeActive(setting: StreamerModeSetting | null, detected: boolean | null): boolean {
  if (setting === "off") return false;
  if (setting === "always" || setting === null) return true;
  return detected ?? true;
}

export function maskSensitive(value: string, active: boolean): string {
  return active && value ? MASKED : value;
}

export function isMasked(value: string | null | undefined): boolean {
  return value === MASKED;
}

export function redactUserPath(path: string, active: boolean): string {
  return active ? path.replace(USER_FOLDER, `$1${HIDDEN_USER}`) : path;
}
