import { useState } from "react";
import { Icon } from "@iconify/react";
import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { toast } from "react-hot-toast";
import { useTranslation } from "react-i18next";
import { useNavigate } from "react-router-dom";
import { useAsyncResource } from "../../../hooks/useAsyncResource";
import { listClips } from "../../../services/clip-service";
import { getImageThumbnail, listProfileScreenshots } from "../../../services/tauri-service";
import { timeOf } from "../../../utils/profile-sort";
import type { ScreenshotInfo } from "../../../types/profile";
import { useShareDialog } from "../../../hooks/useShareDialog";
import { ABOVE_IMAGE_VIEWER, useGlobalModal } from "../../../hooks/useGlobalModal";
import { ProfileScreenshotModal } from "../../profiles/ProfileScreenshotModal";
import { ConfirmDeleteDialog } from "../../modals/ConfirmDeleteDialog";
import { log } from "../../../utils/logging-utils";
import { useRecentProfiles } from "./useRecentProfiles";
import { WidgetLoading, WidgetMessage } from "./WidgetParts";

const VISIBLE_ITEMS = 4;
const THUMBNAIL_SIZE = 256;

interface Tile {
  key: string;
  src: string | null;
  label?: string;
}

function TileGrid({ tiles, onOpen }: { tiles: Tile[]; onOpen: (index: number) => void }) {
  return (
    <div className="grid grid-cols-2 gap-1.5">
      {tiles.map((tile, index) => (
        <button
          key={tile.key}
          onClick={() => onOpen(index)}
          className="group relative aspect-video rounded overflow-hidden bg-black/40 hover:ring-2 hover:ring-white/30 transition"
        >
          {tile.src && <img src={tile.src} alt="" className="w-full h-full object-cover" />}
          {tile.label && (
            <>
              <div className="absolute inset-0 bg-gradient-to-t from-black/80 to-transparent" />
              <Icon
                icon="solar:play-bold"
                className="absolute inset-0 m-auto w-6 h-6 text-white opacity-0 group-hover:opacity-100 transition-opacity"
              />
              <span className="absolute left-1 right-1 bottom-0.5 font-minecraft text-[10px] text-white/80 truncate normal-case text-left">
                {tile.label}
              </span>
            </>
          )}
        </button>
      ))}
    </div>
  );
}

export function ClipsWidget() {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const { data: tiles, loading } = useAsyncResource<Tile[]>(
    async () =>
      (await listClips())
        .sort((a, b) => b.createdAt - a.createdAt)
        .slice(0, VISIBLE_ITEMS)
        .map((clip) => ({ key: clip.path, src: clip.thumbnail && convertFileSrc(clip.thumbnail), label: clip.name })),
    [],
    [],
  );
  if (loading) return <WidgetLoading />;
  if (tiles.length === 0) return <WidgetMessage icon="solar:videocamera-record-bold" text={t("rail_widgets.clips.empty")} />;
  return <TileGrid tiles={tiles} onOpen={() => navigate("/clips")} />;
}

interface ScreenshotTile extends Tile {
  shot: ScreenshotInfo;
}

const DELETE_MODAL_ID = "rail-delete-screenshot";

export function ScreenshotsWidget() {
  const { t } = useTranslation();
  const [profile] = useRecentProfiles(1);
  const [version, setVersion] = useState(0);
  const [openIndex, setOpenIndex] = useState<number | null>(null);
  const { openShare, isSharing } = useShareDialog();
  const { showModal, hideModal } = useGlobalModal();
  const { data: tiles, loading } = useAsyncResource<ScreenshotTile[]>(
    profile
      ? async () => {
          const recent = (await listProfileScreenshots(profile.id))
            .sort((a, b) => timeOf(b.modified) - timeOf(a.modified))
            .slice(0, VISIBLE_ITEMS);
          return Promise.all(
            recent.map(async (shot) => ({
              key: shot.path,
              shot,
              src: convertFileSrc(await getImageThumbnail(shot.path, THUMBNAIL_SIZE)),
            })),
          );
        }
      : null,
    [profile?.id, version],
    [],
  );
  const open = openIndex !== null ? tiles[openIndex]?.shot ?? null : null;

  if (!profile) return <WidgetMessage icon="solar:gallery-bold" text={t("rail_widgets.no_profile")} />;
  if (loading && tiles.length === 0) return <WidgetLoading />;
  if (tiles.length === 0) return <WidgetMessage icon="solar:gallery-bold" text={t("rail_widgets.screenshots.empty")} />;

  const refresh = () => setVersion((value) => value + 1);

  const remove = (shot: ScreenshotInfo) =>
    showModal(
      DELETE_MODAL_ID,
      <ConfirmDeleteDialog
        isOpen
        itemName={shot.filename}
        onClose={() => hideModal(DELETE_MODAL_ID)}
        onConfirm={async () => {
          try {
            await invoke("delete_file", { filePath: shot.path });
            toast.success(t("screenshots.deleted", { name: shot.filename }));
            setOpenIndex(null);
            refresh();
          } catch (error) {
            log("error", `Failed to delete screenshot: ${error}`);
          } finally {
            hideModal(DELETE_MODAL_ID);
          }
        }}
      />,
      ABOVE_IMAGE_VIEWER,
    );

  const rename = async (name: string) => {
    if (!open) return;
    await invoke<string>("rename_profile_screenshot", { profileId: profile.id, path: open.path, name });
    refresh();
  };

  return (
    <div className="flex flex-col gap-1">
      <div className="px-1 font-minecraft text-[11px] text-white/40 normal-case truncate">
        {t("rail_widgets.screenshots.from", { profile: profile.name })}
      </div>
      <TileGrid tiles={tiles} onOpen={setOpenIndex} />
      <ProfileScreenshotModal
        isOpen={open !== null}
        onClose={() => setOpenIndex(null)}
        screenshot={open}
        sharing={open ? isSharing(open.path) : false}
        onShare={() =>
          open &&
          void openShare(
            { kind: "screenshot", path: open.path, profileId: profile.id },
            { kind: "screenshot", name: open.filename, preview: convertFileSrc(open.path) },
          )
        }
        onDelete={() => open && remove(open)}
        onRename={rename}
        position={openIndex !== null ? { index: openIndex, total: tiles.length } : undefined}
        onNavigate={(delta) => setOpenIndex((index) => (index === null ? null : Math.min(Math.max(index + delta, 0), tiles.length - 1)))}
      />
    </div>
  );
}
