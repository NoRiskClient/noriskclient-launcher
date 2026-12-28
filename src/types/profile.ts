import { ContentType } from "./content";
import { ModPlatform } from "./unified";
import type { SandboxOverrides } from "./launcherConfig";

export type ModLoader = "vanilla" | "forge" | "fabric" | "quilt" | "neoforge";
export type ProfileState =
  | "not_installed"
  | "installing"
  | "installed"
  | "running"
  | "error";

export type LoaderVersionReason = 
  | "profile_default"
  | "norisk_pack"
  | "user_overwrite"
  | "not_resolved";

export interface ResolvedLoaderVersion {
  version: string | null;
  reason: LoaderVersionReason;
}

interface ImageSourceBase {
  type: "url" | "relativePath" | "relativeProfile" | "absolutePath" | "base64";
}

export interface ImageSourceUrl extends ImageSourceBase {
  type: "url";
  url: string;
}

export interface ImageSourceRelativePath extends ImageSourceBase {
  type: "relativePath";
  path: string;
}

export interface ImageSourceRelativeProfile extends ImageSourceBase {
  type: "relativeProfile";
  path: string;
}

export interface ImageSourceAbsolutePath extends ImageSourceBase {
  type: "absolutePath";
  path: string;
}

export interface ImageSourceBase64 extends ImageSourceBase {
  type: "base64";
  data: string;
  mime_type?: string;
}

export type ImageSource =
  | ImageSourceUrl
  | ImageSourceRelativePath
  | ImageSourceRelativeProfile
  | ImageSourceAbsolutePath
  | ImageSourceBase64;

export type CardBackground =
  | { type: "pattern"; id: number }
  | { type: "screenshot" }
  | { type: "block"; id: string }
  | { type: "image"; source: ImageSource };

export interface ProfileBanner {
  source: ImageSource;
}

export interface MemorySettings {
  min: number;
  max: number;
}

export interface WindowSize {
  width: number;
  height: number;
}

export interface ProfileSettings {
  java_path: string | null;       // Option<String> -> string | null
  use_custom_java_path: boolean; // Added boolean flag
  use_overwrite_loader_version: boolean; // Added boolean flag for loader version overwrite
  overwrite_loader_version: string | null; // LEGACY single-slot; read-only path, writes go through the map below. Kept for old-profile compat.
  /**
   * Per-loader override map. Keys match `ModLoader::as_str()` ("fabric",
   * "forge", "quilt", "neoforge"). Lets a profile hold distinct pinned
   * versions for each loader, so fabric → forge → fabric restores the
   * earlier fabric pick. Legacy profiles get the legacy field mirrored
   * into it on the first save (backend handler). Optional because Rust
   * uses `skip_serializing_if = "is_empty"` — absent when empty.
   */
  overwrite_loader_versions?: Record<string, string>;
  memory: MemorySettings;
  resolution: WindowSize | null;
  fullscreen: boolean;
  extra_game_args: string[];           // Vec<String> -> string[] (Renamed from extra_args)
  use_custom_jvm_args: boolean;
  jvm_args: string;
  quick_play_path: string | null;   // Option<String> -> string | null (Quick Play path)
  sandbox?: SandboxOverrides;
}

export interface SymlinkInfo {
  link_path: string; // Relative path within profile
  target_path: string; // Absolute target path
  link_type: string; // "junction", "symlink", or "hardlink"
  is_directory: boolean;
}

interface ModSourceBase {
  type: "local" | "url" | "maven" | "embedded" | "modrinth" | "curseforge";
}

export interface ModSourceLocal extends ModSourceBase {
  type: "local";
  file_name: string;
}

export interface ModSourceUrl extends ModSourceBase {
  type: "url";
  url: string;
  file_name: string | null;
}

export interface ModSourceMaven extends ModSourceBase {
  type: "maven";
  coordinates: string;
  repository_url: string | null;
}

export interface ModSourceEmbedded extends ModSourceBase {
  type: "embedded";
  name: string;
}

export interface ModSourceModrinth extends ModSourceBase {
  type: "modrinth";
  project_id: string;
  version_id: string;
  file_name: string;
  download_url: string;
  file_hash_sha1: string | null;
}

export interface ModSourceCurseForge extends ModSourceBase {
  type: "curseforge";
  project_id: string;
  file_id: string;
  file_name: string;
  download_url: string;
  file_hash_sha1: string | null;
}

export type ModSource =
  | ModSourceLocal
  | ModSourceUrl
  | ModSourceMaven
  | ModSourceEmbedded
  | ModSourceModrinth
  | ModSourceCurseForge;

export type ModPackSource =
  | { source: "modrinth"; project_id: string; version_id: string }
  | { source: "curse_forge"; project_id: number; file_id: number };

export interface Mod {
  id: string;
  source: ModSource;
  enabled: boolean;
  display_name: string | null;
  version: string | null;
  game_versions: string[] | null;
  file_name_override: string | null;
  associated_loader: ModLoader | null;
  mod_loaders?: ModLoader[];

  /// Origin modpack identifier in format: "platform:project_id[:version_id]"
  /// Example: "modrinth:AANobbMI:tFw0iWAk" or "curseforge:12345:67890"
  /// None for manually added mods
  modpack_origin?: string | null;

  /// True if automatic updates are enabled for this mod (default: true)
  updates_enabled: boolean;

  /// MC versions the user has explicitly forced this mod to load on,
  /// even if they are not listed in `game_versions`. Populated at install/update
  /// time when the profile's MC version is missing from the upstream metadata.
  force_include_versions: string[];
}

export interface NoriskModIdentifier {
  pack_id: string;
  mod_id: string;
  game_version: string;
  loader: ModLoader;
}

export interface NoriskInformation {
  is_experimental: boolean;
  is_main_version?: boolean;
}

export interface ModPackInfo {
  source: ModPackSource;
  file_hash?: string | null;
}

export interface Profile {
  id: string;
  name: string;
  path: string;
  game_version: string;
  loader: ModLoader;
  loader_version: string | null;
  created: string;
  last_played: string | null;
  settings: ProfileSettings;
  state: ProfileState;
  // Entries from get_all_profiles_and_last_played (the profile store list) ship
  // mods as [] to keep the IPC payload small; use mod_count there.
  // get_profile returns the full mods list and no mod_count.
  mods: Mod[];
  mod_count?: number;
  selected_norisk_pack_id: string | null;
  disabled_norisk_mods_detailed: NoriskModIdentifier[];
  source_standard_profile_id: string | null;
  group: string | null;
  use_shared_minecraft_folder: boolean;
  is_standard_version: boolean;
  is_temporary?: boolean;
  description: string | null;
  banner: ProfileBanner | null;
  background: CardBackground | null;
  norisk_information: NoriskInformation | null;
  modpack_info?: ModPackInfo | null;
  preferred_account_id: string | null;
  playtime_seconds?: number;
  sync_pack_ids: string[];
}

export interface ProfileGroup {
  id: string;
  name: string;
  profiles: string[];
}

export interface VersionInfo {
  id: string;
  label: string;
  icon?: string;
  isCustom?: boolean;
  profileId: string;
  isMainVersion?: boolean;
}

export type ProfileFilterType = "all" | "custom" | "standard";

export interface CreateProfileParams {
  name: string;
  game_version: string;
  loader: string;
  loader_version?: string;
  selected_norisk_pack_id?: string;
  use_shared_minecraft_folder?: boolean;
}

export interface ProfileSettingsPatch {
  java_path?: string | null;
  use_custom_java_path?: boolean;
  use_overwrite_loader_version?: boolean;
  overwrite_loader_version?: string | null;
  overwrite_loader_versions?: Record<string, string>;
  memory?: MemorySettings;
  resolution?: WindowSize | null;
  fullscreen?: boolean;
  extra_game_args?: string[];
  use_custom_jvm_args?: boolean;
  jvm_args?: string;
  quick_play_path?: string | null;
  sandbox?: SandboxOverrides;
}

export interface ProfilePatch {
  name?: string;
  game_version?: string;
  loader?: ModLoader;
  loader_version?: string | null;
  settings?: ProfileSettingsPatch;
  selected_norisk_pack_id?: string | null;
  group?: string | null;
  use_shared_minecraft_folder?: boolean;
  description?: string | null;
  norisk_information?: NoriskInformation | null;
  preferred_account_id?: string | null;
  background?: CardBackground | null;
}

export interface CopyProfileParams {
  source_profile_id: string;
  new_profile_name: string;
  use_shared_minecraft_folder?: boolean;
  include_files?: string[];
  copy_all_files?: boolean;
}

export type ExportPackFormat = "noriskpack" | "mrpack" | "curseforge";

export interface ExportProfileParams {
  profile_id: string;
  file_name: string;
  include_files?: string[];
  open_folder: boolean;
  format?: ExportPackFormat;
  allow_missing_mods?: boolean;
}

export interface MissingMod {
  name: string;
  file_name: string | null;
}

export type PackExportOutcome =
  | { status: "exported"; path: string; missing_mods: MissingMod[] }
  | { status: "missing_mods"; missing_mods: MissingMod[] };

// --- Payload for upload_profile_icon command ---
export interface UploadProfileIconPayload {
  path?: string;      // Source path of the image file (optional)
  profileId: string; // UUID of the profile (as string)
  iconUrl?: string;  // Optional URL to download the image from
  imageType: string; // "icon" or "background"
}

// --- Types for Commands ---

/**
 * Parameters for the `copy_world` Tauri command.
 */
export interface CopyWorldParams {
  source_profile_id: string; // Uuid
  source_world_folder: string;
  target_profile_id: string; // Uuid
  target_world_name: string;
}

// --- Types for check_content_installed command ---

/**
 * Parameters for the `is_content_installed` Tauri command.
 */
export interface CheckContentParams {
  profile_id: string; // Uuid -> string
  project_id?: string | null;
  version_id?: string | null;
  file_hash_sha1?: string | null;
  file_name?: string | null;
  project_type?: string | null;
  game_version?: string | null;
  loader?: string | null;
  pack_version_number?: string | null;
}

/**
 * Return type for the `is_content_installed` Tauri command.
 */
export interface FoundItemDetails {
  item_type: ContentType;
  item_id?: string;
  file_name?: string;
  display_name?: string;
}

/**
 * Details about an item when it comes from a NoRisk Pack
 */
export interface NoRiskPackItemDetails {
  is_enabled: boolean;
  norisk_mod_identifier?: NoriskModIdentifier;
}

export interface ContentInstallStatus {
  is_included_in_norisk_pack: boolean;
  is_installed: boolean;
  is_specific_version_in_pack: boolean;
  is_enabled?: boolean;
  found_item_details?: FoundItemDetails;
  norisk_pack_item_details?: NoRiskPackItemDetails;
}

/**
 * Request parameters for a single content item in a batch check
 */
export interface ContentCheckRequest {
  project_id?: string | null;
  version_id?: string | null;
  file_hash_sha1?: string | null;
  file_name?: string | null;
  project_type?: string | null;
  game_version?: string | null;
  loader?: string | null;
  pack_version_number?: string | null;
  request_id?: string | null; // Optional client ID to match requests with responses
}

/**
 * Parameters for the `batch_check_content_installed` Tauri command.
 */
export interface BatchCheckContentParams {
  profile_id: string; // Uuid -> string
  requests: ContentCheckRequest[];
}

/**
 * Result for a single content check request in the batch response
 */
export interface ContentCheckResult {
  request_id?: string | null; // Same ID that was provided in the request
  status: ContentInstallStatus;
  project_id?: string | null;
  version_id?: string | null;
  file_name?: string | null;
  project_type?: string | null;
}

/**
 * Return type for the `batch_check_content_installed` Tauri command.
 */
export interface BatchContentInstallStatus {
  results: ContentCheckResult[];
}

// Added: Type for Screenshot Information
export interface ScreenshotInfo {
  filename: string;
  path: string;
  modified: string | null; // DateTime<Utc> -> string (ISO 8601) | null
}

// --- New Type for All Profiles and Last Played ---
export interface AllProfilesAndLastPlayed {
  all_profiles: Profile[];
  last_played_profile_id: string | null;
}

// --- Generic Content Types ---

// Ensure ContentType enum/type is comprehensive if not already defined elsewhere
// For this example, assuming it's similar to the Rust enum and defined in ./content.ts
// export enum ContentType { ResourcePack, ShaderPack, DataPack, Mod }

export interface GenericModrinthInfo {
  project_id: string;
  version_id: string;
  name: string;
  version_number: string;
  download_url?: string | null; // Making it optional as in Rust struct
  icon_url?: string | null;
}

export interface GenericCurseForgeInfo {
  project_id: string;
  file_id: string;
  name: string;
  version_number: string;
  download_url?: string | null; // Making it optional as in Rust struct
  icon_url?: string | null;
  fingerprint?: number; // CurseForge file fingerprint for update checking
}

export interface LocalContentItem {
  filename: string;
  path_str: string;
  sha1_hash?: string | null;
  file_size: number; // u64 in Rust maps to number in TS
  is_disabled: boolean;
  is_directory: boolean;
  content_type: ContentType;
  modrinth_info?: GenericModrinthInfo | null;
  curseforge_info?: GenericCurseForgeInfo | null;
  platform?: ModPlatform | null; // Platform this mod came from
  source_type?: string | null; // For identifying "custom" mods
  norisk_info?: NoriskModIdentifier | null; // Identifier for NoRiskMods
  fallback_version?: string | null; // Fallback version from compatibility target
  id?: string | null; // Added optional ID field from ModProfileEntry.id
  associated_loader?: ModLoader | null; // Added associated_loader from ModProfileEntry
  // Neue Felder für ModPack-Integration
  modpack_origin?: string | null; // "modrinth:project_id" oder "curseforge:project_id:file_id"
  updates_enabled?: boolean | null; // null = Standard (true), true/false = explizit gesetzt
  added_at_ms?: number | null;
  // Frontend specific fields can be added here if needed, e.g., for UI state
  // local_icon_data_url?: string; // Example if we were to add this later
}

// --- Params for get_local_content command ---
export type CacheBehaviour =
  | "stale_while_revalidate"
  | "must_revalidate"
  | "bypass";

export interface LoadItemsParams {
  profile_id: string; // UUID
  content_type: ContentType; // Enum: ResourcePack, ShaderPack, DataPack
  calculate_hashes: boolean;
  fetch_modrinth_data: boolean;
  cache_behaviour?: CacheBehaviour;
}

// --- Migration types ---
export type MigrationDirection = "None" | "FromGroupToInstance" | "FromInstanceToGroup";

export interface MigrationInfo {
  direction: MigrationDirection;
  source_path?: string | null;
  target_path?: string | null;
}
