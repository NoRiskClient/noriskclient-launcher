import { useCallback, useEffect, useState } from "react";
import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";
import { toast } from "react-hot-toast";
import { open } from "@tauri-apps/plugin-dialog";

import type { FileNode } from "../../../../types/fileSystem";
import type { Profile } from "../../../../types/profile";
import { addProfileFiles, getProfileDirectoryLevel, getProfileDirectorySize } from "../../../../services/profile-service";
import { parseErrorMessage } from "../../../../utils/error-utils";
import { formatBytes, formatRelativeTime } from "../../../../utils/format-relative-time";
import { openProfileFolder } from "../../../../utils/open-profile-folder";
import { ContentActionButtons } from "../../../ui/ContentActionButtons";
import { Tooltip } from "../../../ui/Tooltip";
import { EmptyStateV3 } from "../shared/EmptyStateV3";

interface FilesTabV3Props {
  profile: Profile;
}

export function FilesTabV3({ profile }: FilesTabV3Props) {
  const { t } = useTranslation();
  const [folders, setFolders] = useState<string[]>([]);
  const [entries, setEntries] = useState<FileNode[] | null>(null);
  const [folderSize, setFolderSize] = useState<number | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [reloads, setReloads] = useState(0);
  const [adding, setAdding] = useState(false);
  const subPath = folders.join("/");

  useEffect(() => {
    let cancelled = false;
    setError(null);
    getProfileDirectoryLevel(profile.id, subPath)
      .then((level) => {
        if (!cancelled) setEntries(level.children);
      })
      .catch((err) => {
        if (cancelled) return;
        setEntries(null);
        setError(parseErrorMessage(err));
      });
    return () => {
      cancelled = true;
    };
  }, [profile.id, subPath, reloads]);

  useEffect(() => {
    let cancelled = false;
    setFolderSize(null);
    getProfileDirectorySize(profile.id, subPath)
      .then((size) => {
        if (!cancelled) setFolderSize(size);
      })
      .catch((err) => console.warn("Could not read the folder size:", err));
    return () => {
      cancelled = true;
    };
  }, [profile.id, subPath, reloads]);

  const refresh = useCallback(() => setReloads((count) => count + 1), []);

  const openFolder = (next: string[]) => {
    setEntries(null);
    setFolders(next);
  };

  const addFiles = async () => {
    setAdding(true);
    try {
      const picked = await open({ multiple: true, title: t("profiles.v3.files.add") });
      if (!picked) return;
      const skipped = await addProfileFiles(profile.id, subPath, picked);
      if (skipped.length < picked.length) toast.success(t("profiles.v3.files.added"));
      if (skipped.length > 0) toast.error(t("profiles.v3.files.skipped", { names: skipped.join(", ") }));
      refresh();
    } catch (err) {
      toast.error(t("profiles.v3.files.addFailed", { error: parseErrorMessage(err) }));
    } finally {
      setAdding(false);
    }
  };

  return (
    <div className="flex flex-col min-h-0 flex-1">
      <div className="flex items-center gap-3 px-5 py-2.5 border-b border-white/10 flex-shrink-0 bg-black/20">
        <div className="flex-1 min-w-0 flex items-center flex-wrap gap-1 font-minecraft text-sm">
          {[profile.name, ...folders].map((name, depth) => (
            <span key={depth} className="flex items-center gap-1 min-w-0">
              {depth > 0 && <span className="text-white/30">/</span>}
              <button
                type="button"
                disabled={depth === folders.length}
                onClick={() => openFolder(folders.slice(0, depth))}
                className="truncate text-white/60 enabled:hover:text-white disabled:text-white transition-colors"
              >
                {name}
              </button>
            </span>
          ))}
        </div>
        {!!folderSize && (
          <Tooltip content={t("profiles.v3.files.size")}>
            <span className="flex items-center gap-1.5 flex-shrink-0 font-minecraft text-sm text-white/60 whitespace-nowrap">
              <Icon icon="solar:ssd-round-bold" className="w-3.5 h-3.5" />
              {formatBytes(folderSize)}
            </span>
          </Tooltip>
        )}
        <ContentActionButtons
          size="sm"
          actions={[
            {
              id: "refresh",
              icon: "solar:refresh-bold",
              variant: "text",
              tooltip: t("profiles.v3.toolbar.refresh"),
              onClick: refresh,
            },
            {
              id: "open-folder",
              icon: "solar:folder-bold",
              variant: "text",
              tooltip: t("profiles.openFolder"),
              onClick: () => openProfileFolder(profile.id, subPath),
            },
            {
              id: "add",
              label: t("profiles.v3.files.add"),
              icon: "solar:add-circle-bold",
              variant: "highlight",
              disabled: adding,
              onClick: addFiles,
            },
          ]}
        />
      </div>

      <div className="flex-1 min-h-0 overflow-y-auto custom-scrollbar p-5">
        {error && <EmptyStateV3 icon="solar:danger-triangle-bold" title={error} />}
        {entries?.length === 0 && <EmptyStateV3 icon="solar:folder-bold" title={t("profiles.v3.files.empty")} />}
        {entries?.map((entry) => (
          <button
            key={entry.name}
            type="button"
            disabled={!entry.is_dir}
            onClick={() => openFolder([...folders, entry.name])}
            className="w-full flex items-center gap-3 px-3 py-2 rounded text-left font-minecraft text-sm border-b border-white/5 text-white/80 enabled:hover:bg-white/5 enabled:hover:text-white transition-colors"
          >
            <Icon
              icon={entry.is_dir ? "solar:folder-bold" : "solar:file-text-linear"}
              className="w-4 h-4 flex-shrink-0 text-white/50"
            />
            <span className="flex-1 min-w-0 truncate" title={entry.name}>{entry.name}</span>
            {!entry.is_dir && <span className="text-xs text-white/40 whitespace-nowrap">{formatBytes(entry.size)}</span>}
            {entry.last_modified && (
              <span className="w-28 text-right text-xs text-white/40 whitespace-nowrap">
                {formatRelativeTime(new Date(entry.last_modified * 1000).toISOString())}
              </span>
            )}
          </button>
        ))}
      </div>
    </div>
  );
}
