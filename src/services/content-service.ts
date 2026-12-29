import type { DroppedKind } from "../lib/dropped-content";
import { invoke } from '@tauri-apps/api/core';
import { toast } from 'react-hot-toast';
import i18n from '../i18n/i18n';
import { ContentType } from '../types/content';
import type { ContentInstallTarget, UninstallContentPayload, ToggleContentPayload, InstallContentPayload, InstalledContent, InstallLocalContentPayload, SwitchContentVersionPayload, ToggleModUpdatesPayload, BulkToggleModUpdatesPayload, CopyContentsRequest, CopyContentsResult } from '../types/content';
import { addContentToSyncPack, removeContentFromSyncPack } from './sync-pack-service';

/**
 * Uninstalls content from a specified profile based on the provided payload.
 *
 * @param payload - The criteria for uninstallation, such as profile ID and SHA1 hash.
 * @returns A promise that resolves if the uninstallation is successful, or rejects with an error.
 */
export async function uninstallContentFromProfile(
  payload: UninstallContentPayload,
): Promise<void> {
  try {
    await invoke<void>('uninstall_content_from_profile', { payload });
    console.log(
      `Successfully requested content uninstallation for profile ${payload.profile_id} with criteria:`, 
      payload
    );
  } catch (error) {
    console.error(
      `Error uninstalling content for profile ${payload.profile_id} with criteria:`, 
      payload, 
      '\nError:', 
      error
    );
    throw error
  }
}

/**
 * Toggles the enabled state of content within a specified profile.
 *
 * @param payload - The criteria for identifying the content and the desired new state.
 * @returns A promise that resolves if the toggle is successful, or rejects with an error.
 */
export interface BatchToggleResult {
  mods_changed: number;
  norisk_changed: { mod_id: string; enabled: boolean }[];
  files_changed: number;
  failed: number;
}

export interface BatchUninstallResult {
  mods_removed: number;
  files_deleted: number;
  failed: number;
}

export async function uninstallContentsFromProfile(
  payloads: UninstallContentPayload[],
): Promise<BatchUninstallResult> {
  return invoke<BatchUninstallResult>('uninstall_contents_from_profile', { payloads });
}

export async function toggleContentsFromProfile(
  payloads: ToggleContentPayload[],
): Promise<BatchToggleResult> {
  return invoke<BatchToggleResult>('toggle_contents_from_profile', { payloads });
}

export async function toggleContentFromProfile(
  payload: ToggleContentPayload,
): Promise<void> {
  try {
    await invoke<void>('toggle_content_from_profile', { payload });
    console.log(
      `Successfully requested content toggle for profile ${payload.profile_id} to enabled=${payload.enabled} with criteria:`, 
      payload
    );
    // Consider toast: toast.success("Content state updated.");
  } catch (error) {
    console.error(
      `Error toggling content for profile ${payload.profile_id} to enabled=${payload.enabled} with criteria:`, 
      payload, 
      '\nError:', 
      error
    );
    // Consider toast: toast.error(`Failed to update content state: ${error}`);
    throw error;
  }
}

/**
 * Installs content into a specified profile based on the provided payload.
 *
 * @param payload - The details of the content to install.
 * @returns A promise that resolves if the installation request is successful, or rejects with an error.
 */
export async function installContentToProfile(
  payload: InstallContentPayload,
): Promise<void> {
  try {
    const installed = await invoke<InstalledContent>('install_content_to_profile', { payload });
    const title = payload.content_name || payload.file_name;
    if (payload.content_type === ContentType.DataPack && installed.content_type === ContentType.Mod) {
      toast(i18n.t('content.install.datapack_as_mod', { title }));
    }
    if (installed.missing_dependencies.length > 0) {
      toast(
        i18n.t('content.install.missing_dependencies', { title, mods: installed.missing_dependencies.join(', ') }),
        { icon: "⚠️", duration: 10000 },
      );
    }
    console.log(
      `Successfully requested content installation for profile ${payload.profile_id}, type: ${payload.content_type}, source: ${payload.source}, name: ${payload.content_name || payload.file_name} with criteria:`,
      payload
    );
    // Consider toast: toast.success("Content installation initiated.");
  } catch (error) {
    console.error(
      `Error installing content for profile ${payload.profile_id}, type: ${payload.content_type}, source: ${payload.source}, name: ${payload.content_name || payload.file_name} with criteria:`,
      payload,
      '\nError:',
      error
    );
    // Consider toast: toast.error(`Failed to install content: ${error}`);
    if ((error as { kind?: string })?.kind === 'SourcesJar') {
      throw new Error(i18n.t('errors.sources_jar', { 0: payload.content_name || payload.file_name }));
    }
    throw error;
  }
}

export async function installContentToTarget(
  payload: InstallContentPayload,
  target?: ContentInstallTarget,
  options?: { pinVersion?: boolean },
): Promise<void> {
  if (target?.type === 'syncPack') {
    return addContentToSyncPack(target.packId, payload, options?.pinVersion);
  }
  return installContentToProfile(payload);
}

export async function uninstallContentFromTarget(
  payload: UninstallContentPayload,
  projectId: string,
  target?: ContentInstallTarget,
): Promise<void> {
  if (target?.type === 'syncPack') {
    return removeContentFromSyncPack(target.packId, projectId);
  }
  return uninstallContentFromProfile(payload);
}

/**
 * Installs local content (e.g., JARs from file paths) into a specified profile.
 *
 * @param payload - The details of the local content to install, including file paths and content type.
 * @returns A promise that resolves if the installation request is successful, or rejects with an error.
 */
export async function installLocalContentToProfile(
  payload: InstallLocalContentPayload,
): Promise<void> {
  try {
    await invoke<void>('install_local_content_to_profile', { payload });
    console.log(
      `Successfully requested local content installation for profile ${payload.profile_id}, type: ${payload.content_type}, number of files: ${payload.file_paths.length} with criteria:`, 
      payload
    );
    // Consider toast: toast.success("Local content installation initiated.");
  } catch (error) {
    console.error(
      `Error installing local content for profile ${payload.profile_id}, type: ${payload.content_type}, number of files: ${payload.file_paths.length} with criteria:`, 
      payload, 
      '\nError:', 
      error
    );
    // Consider toast: toast.error(`Failed to install local content: ${error}`);
    throw error;
  }
}

/**
 * Switches the version of an installed content item in a specified profile.
 *
 * @param payload - The details for identifying the content and the new version information.
 * @returns A promise that resolves if the version switch is successful, or rejects with an error.
 */
export async function switchContentVersion(
  payload: SwitchContentVersionPayload,
): Promise<void> {
  try {
    await invoke<void>('switch_content_version', { payload });
    console.log(
      `Successfully requested content version switch for profile ${payload.profile_id}, type: ${payload.content_type}, new_version: ${payload.new_version_details?.version_number || 'N/A'}`,
      payload
    );
    // Consider toast: toast.success("Content version switch initiated.");
  } catch (error) {
    console.error(
      `Error switching content version for profile ${payload.profile_id}, type: ${payload.content_type}`,
      payload,
      '\nError:',
      error
    );
    // Consider toast: toast.error(`Failed to switch content version: ${error}`);
    throw error;
  }
}

/**
 * Toggles mod update settings for a single mod in a specified profile.
 *
 * @param payload - The details of the mod update settings to toggle.
 * @returns A promise that resolves if the toggle is successful, or rejects with an error.
 */
export async function toggleModUpdates(
  payload: ToggleModUpdatesPayload,
): Promise<void> {
  try {
    await invoke<void>('toggle_mod_updates', { payload });
    console.log(
      `Successfully toggled mod updates for profile ${payload.profile_id}, mod ${payload.mod_id} to updates_enabled=${payload.updates_enabled}`
    );
  } catch (error) {
    console.error(
      `Error toggling mod updates for profile ${payload.profile_id}, mod ${payload.mod_id}:`,
      error
    );
    throw error;
  }
}

/**
 * Bulk toggles mod update settings for multiple mods in a specified profile.
 * This is more efficient than calling toggleModUpdates multiple times.
 *
 * @param payload - The details of multiple mod update settings to toggle.
 * @returns A promise that resolves if all toggles are successful, or rejects with an error.
 */
export async function bulkToggleModUpdates(
  payload: BulkToggleModUpdatesPayload,
): Promise<void> {
  try {
    await invoke<void>('bulk_toggle_mod_updates', { payload });
    console.log(
      `Successfully bulk toggled mod updates for profile ${payload.profile_id}, ${payload.mod_updates.length} mods`
    );
  } catch (error) {
    console.error(
      `Error bulk toggling mod updates for profile ${payload.profile_id}, ${payload.mod_updates.length} mods:`,
      error
    );
    throw error;
  }
} 

export function copyContentsToProfile(request: CopyContentsRequest): Promise<CopyContentsResult> {
  return invoke<CopyContentsResult>('copy_contents_to_profile', { request });
}

export function detectDroppedContent(filePaths: string[]): Promise<DroppedKind[]> {
  return invoke<DroppedKind[]>('detect_dropped_content', { filePaths });
}

export function importSchematicsToProfile(profileId: string, filePaths: string[]): Promise<void> {
  return invoke<void>('import_schematics_to_profile', { profileId, filePaths });
}
