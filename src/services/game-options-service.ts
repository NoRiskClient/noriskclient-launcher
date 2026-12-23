import { invoke } from "@tauri-apps/api/core";

import type { GameOption, GameOptionsUsage } from "../types/gameOptions";

export const getProfileOptions = (profileId: string): Promise<GameOption[] | null> =>
  invoke("get_profile_options", { profileId });

export const editProfileOptions = (profileId: string, edits: GameOption[]): Promise<void> =>
  invoke("edit_profile_options", { profileId, edits });

export const getProfileOptionsUsage = (profileId: string): Promise<GameOptionsUsage> =>
  invoke("get_profile_options_usage", { profileId });
