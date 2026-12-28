import type { TFunction } from "i18next";
import { toast } from "react-hot-toast";
import { invoke } from "@tauri-apps/api/core";
import { writeImage } from "@tauri-apps/plugin-clipboard-manager";

import type { ScreenshotInfo } from "../types/profile";
import { revealItemInDir } from "./opener-utils";
import { parseErrorMessage } from "./error-utils";
import { logError } from "./logging-utils";
import { translateApiError } from "./nrc-error-translations";

export async function copyScreenshotImage(path: string, t: TFunction): Promise<void> {
  await toast
    .promise(writeImage(path), {
      loading: t("screenshots.copying"),
      success: t("screenshots.copy_success"),
      error: (err) => t("screenshots.copy_failed", { error: translateApiError(err) }),
    })
    .catch((err) => logError(`Failed to copy screenshot image: ${err}`));
}

export async function revealScreenshot(path: string, t: TFunction): Promise<void> {
  try {
    await revealItemInDir(path);
  } catch (err) {
    logError(`Failed to reveal screenshot in folder: ${err}`);
    toast.error(t("profiles.errors.open_folder_failed"));
  }
}

export async function deleteScreenshots(screenshots: ScreenshotInfo[], t: TFunction): Promise<Set<string>> {
  const deleted = new Set<string>();
  const failures: { name: string; error: string }[] = [];
  for (const { path, filename } of screenshots) {
    try {
      await invoke("delete_file", { filePath: path });
      deleted.add(path);
    } catch (err) {
      logError(`Failed to delete screenshot ${path}: ${parseErrorMessage(err)}`);
      failures.push({ name: filename, error: translateApiError(err) });
    }
  }

  const isBatch = screenshots.length > 1;
  if (deleted.size > 0) {
    toast.success(
      isBatch
        ? t("profiles.v3.screenshots.batchDeleteSuccess", { count: deleted.size })
        : t("screenshots.deleted", { name: screenshots[0].filename }),
    );
  }
  if (failures.length > 0) {
    const [first, ...others] = failures;
    toast.error(
      isBatch
        ? t("content_manager.errors.batch_delete_failed", {
            errors: `${first.name}: ${first.error}${others.length > 0 ? ` (+${others.length})` : ""}`,
          })
        : t("content_manager.errors.delete_failed", first),
    );
  }
  return deleted;
}
