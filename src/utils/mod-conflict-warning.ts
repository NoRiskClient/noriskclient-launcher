import { toast } from "react-hot-toast";
import i18n from "../i18n/i18n";
import UnifiedService from "../services/unified-service";
import { logWarn } from "./logging-utils";

const MAX_SHOWN = 4;

export async function warnAboutModConflicts(profileId: string): Promise<void> {
  try {
    const conflicts = await UnifiedService.findModConflicts(profileId);
    if (conflicts.length === 0) return;
    const mods = conflicts
      .slice(0, MAX_SHOWN)
      .map((conflict) => `${conflict.name} ${conflict.version} ↔ ${conflict.other_name} ${conflict.other_version}`)
      .join("\n");
    toast.error(i18n.t("content_manager.mod_conflicts", { mods }), {
      id: `mod-conflicts-${profileId}`,
      duration: 15000,
      style: { whiteSpace: "pre-line" },
    });
  } catch (err) {
    logWarn(`Could not check whether the mods fit each other: ${err}`);
  }
}
