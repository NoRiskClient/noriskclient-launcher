/**
 * Information about an available update.
 */
export interface UpdateInfo {
  /** The version number of the available update */
  version: string;
  /** The release date (optional) */
  date?: string;
  /** Release notes or changelog (optional) */
  body?: string;
  from_store: boolean;
}

export interface LauncherUpdate extends UpdateInfo {
  ready: boolean;
}
