import type { MouseEvent } from "react";
import { useTranslation } from "react-i18next";
import { toast } from "react-hot-toast";
import { openPath } from "@tauri-apps/plugin-opener";
import { writeText } from "@tauri-apps/plugin-clipboard-manager";

import type { FileNode } from "../../../../types/fileSystem";
import { useConfirmDialog } from "../../../../hooks/useConfirmDialog";
import { deleteProfileEntry, renameProfileEntry } from "../../../../services/profile-service";
import { translateApiError } from "../../../../utils/nrc-error-translations";
import { revealItemInDir } from "../../../../utils/opener-utils";
import { type ActionMenuItem, useActionMenu } from "../../../ui/useActionMenu";

interface FileEntryMenuOptions {
  profileId: string;
  subPath: string;
  showInLauncher: (entry: FileNode) => boolean;
  onChanged: () => void;
}

export function useFileEntryMenu({ profileId, subPath, showInLauncher, onChanged }: FileEntryMenuOptions) {
  const { t } = useTranslation();
  const menu = useActionMenu();
  const { confirm, confirmDialog } = useConfirmDialog();

  const attempt = async (action: () => Promise<void>) => {
    try {
      await action();
    } catch (err) {
      toast.error(translateApiError(err));
    }
  };

  const openEntry = async (entry: FileNode) => {
    if (!showInLauncher(entry)) await openPath(entry.path);
  };

  const copyPath = async (entry: FileNode) => {
    await writeText(entry.path);
    toast.success(t("profiles.v3.files.pathCopied"));
  };

  const rename = async (entry: FileNode) => {
    const name = await confirm({
      type: "input",
      title: t("screenshots.rename"),
      inputLabel: t("clips.gallery.rename_label"),
      inputInitialValue: entry.name,
      inputRequired: true,
      confirmText: t("common.save"),
    });
    if (typeof name !== "string" || name === entry.name) return;
    await renameProfileEntry(profileId, subPath, entry.name, name);
    onChanged();
  };

  const remove = async (entry: FileNode) => {
    const confirmed = await confirm({
      type: "danger",
      title: t("common.delete"),
      message: t(entry.is_dir ? "profiles.v3.files.deleteFolder" : "profiles.v3.files.deleteFile", { name: entry.name }),
      confirmText: t("common.delete"),
    });
    if (!confirmed) return;
    await deleteProfileEntry(profileId, subPath, entry.name);
    onChanged();
  };

  const openMenu = (entry: FileNode, event: MouseEvent) => {
    const item = (
      id: string,
      label: string,
      icon: string,
      action: (entry: FileNode) => Promise<void>,
      extra?: Partial<ActionMenuItem>,
    ): ActionMenuItem => ({ id, label, icon, onClick: () => void attempt(() => action(entry)), ...extra });

    menu.open(
      entry.name,
      [
        item("open", t("share.open"), entry.is_dir ? "solar:folder-bold" : "solar:file-text-bold", openEntry),
        item("reveal", t("clips.gallery.reveal"), "solar:folder-with-files-bold", (e) => revealItemInDir(e.path)),
        item("copy-path", t("sandbox.folders.copy"), "solar:copy-bold", copyPath),
        item("rename", t("screenshots.rename"), "solar:pen-bold", rename, { separator: true }),
        item("delete", t("common.delete"), "solar:trash-bin-trash-bold", remove, { destructive: true }),
      ],
      event,
    );
  };

  return {
    openMenu,
    element: (
      <>
        {menu.element}
        {confirmDialog}
      </>
    ),
  };
}
