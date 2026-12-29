import {
  type UnifiedModSearchParams,
  type UnifiedModSearchResponse,
  type UnifiedModVersionsParams,
  type UnifiedModpackVersionsResponse,
  type UnifiedVersionResponse,
  type UnifiedUpdateCheckRequest,
  type UnifiedUpdateCheckResponse,
  type UnifiedVersion,
  type ModpackSwitchRequest,
  type ModpackSwitchResponse,
} from "../types/unified";
import type { CacheBehaviour, ModPackSource } from "../types/profile";
import type { SwitchContentVersionPayload, ContentType } from "../types/content";
import type { LocalContentItem } from "../types/profile";
import { invoke } from "@tauri-apps/api/core";
import { warnAboutMissingDependencies } from "../utils/missing-dependency-warning";

export interface ModConflict {
    name: string;
    version: string;
    other_name: string;
    other_version: string;
}

export interface BatchUpdateResult {
    applied: number[];
    failed: number[];
    missing_dependencies: string[];
}

class UnifiedService {
    static async searchMods(params: UnifiedModSearchParams): Promise<UnifiedModSearchResponse> {
        return invoke<UnifiedModSearchResponse>("search_mods_unified_command", { params });
    }

    static async getModVersions(params: UnifiedModVersionsParams): Promise<UnifiedVersionResponse> {
        return invoke<UnifiedVersionResponse>("get_mod_versions_unified_command", { params });
    }

    static async checkModUpdates(request: UnifiedUpdateCheckRequest, cacheBehaviour?: CacheBehaviour): Promise<UnifiedUpdateCheckResponse> {
        return invoke<UnifiedUpdateCheckResponse>("check_mod_updates_unified_command", { request, cacheBehaviour });
    }

    static async getModpackVersions(modpackSource: ModPackSource, cacheBehaviour?: CacheBehaviour): Promise<UnifiedModpackVersionsResponse> {
        return invoke<UnifiedModpackVersionsResponse>("get_modpack_versions_unified_command", {
            modpackSource,
            cacheBehaviour
        });
    }

    static buildSwitchContentVersionPayload(
        profileId: string,
        contentType: ContentType,
        currentItem: LocalContentItem,
        newVersion: UnifiedVersion
    ): SwitchContentVersionPayload {
        return {
            profile_id: profileId,
            content_type: contentType,
            current_item_details: { ...currentItem, path_str: currentItem.path_str },
            new_version_details: newVersion,
        };
    }

    static async switchContentVersion(
        profileId: string,
        contentType: ContentType,
        currentItem: LocalContentItem,
        newVersion: UnifiedVersion
    ): Promise<string[]> {
        const payload = UnifiedService.buildSwitchContentVersionPayload(
            profileId,
            contentType,
            currentItem,
            newVersion
        );

        return invoke("switch_content_version", { payload });
    }

    static async switchContentVersions(
        payloads: SwitchContentVersionPayload[]
    ): Promise<BatchUpdateResult> {
        const result = await invoke<BatchUpdateResult>("update_contents_from_profile", { payloads });
        warnAboutMissingDependencies("content_manager.missing_dependencies", result.missing_dependencies);
        return result;
    }

    static async findModConflicts(profileId: string): Promise<ModConflict[]> {
        return invoke<ModConflict[]>("find_mod_conflicts", { profileId });
    }

    static async switchModpackVersion(request: ModpackSwitchRequest): Promise<ModpackSwitchResponse> {
        console.log("Switching modpack version", request);

        return invoke("switch_modpack_version_command", { request });
    }

    static async getCurseForgeFileChangelog(modId: number, fileId: number): Promise<string> {
        console.log("Getting CurseForge file changelog:", { modId, fileId });

        return invoke("get_curseforge_file_changelog_command", { modId, fileId });
    }
}

export default UnifiedService;
