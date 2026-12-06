import { useState } from "react";
import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";
import { toast } from "react-hot-toast";
import { open } from "@tauri-apps/plugin-dialog";
import { Modal } from "../ui/Modal";
import { Button } from "../ui/buttons/Button";
import { cn } from "../../lib/utils";
import { BLOCK_ICONS } from "../../data/block-icons";
import { CARD_PATTERNS, blockUrl, sameBackground } from "../../lib/card-backgrounds";
import { uploadProfileImages } from "../../services/profile-service";
import { useProfileStore } from "../../store/profile-store";
import { useThemeStore } from "../../store/useThemeStore";
import { handleIconImgLoad } from "../../lib/texture-image";
import { log } from "../../utils/logging-utils";
import type { CardBackground, Profile } from "../../types/profile";
import { CardBackgroundLayer } from "./ProfileCardBackdrop";
import { refreshCardImage } from "../../hooks/useCardImage";

interface CardBackgroundPickerProps {
  profile: Profile;
  onClose: () => void;
}

export function CardBackgroundPicker({ profile, onClose }: CardBackgroundPickerProps) {
  const { t } = useTranslation();
  const accent = useThemeStore((state) => state.accentColor.value);
  const patchProfile = useProfileStore((state) => state.patchProfile);
  const getProfile = useProfileStore((state) => state.getProfile);
  const refreshSingleProfileInStore = useProfileStore((state) => state.refreshSingleProfileInStore);
  const [current, setCurrent] = useState<CardBackground | null>(profile.background);
  const [busy, setBusy] = useState(false);
  const [showUrlInput, setShowUrlInput] = useState(false);
  const [urlValue, setUrlValue] = useState("");
  const [customImage, setCustomImage] = useState(profile.background?.type === "image" ? profile.background : null);

  const save = async (background: CardBackground | null) => {
    setBusy(true);
    try {
      await patchProfile(profile.id, { background });
      setCurrent(background);
    } catch (error) {
      log("error", `[CardBackground] Save failed: ${error}`);
      toast.error(t("profiles.cardBackground.failed"));
    } finally {
      setBusy(false);
    }
  };

  const applyImage = async (source: { path: string } | { iconUrl: string }) => {
    setBusy(true);
    try {
      await uploadProfileImages({ ...source, profileId: profile.id, imageType: "background" });
      refreshCardImage(profile.id);
      const updated = await getProfile(profile.id);
      refreshSingleProfileInStore(updated);
      setCurrent(updated.background);
      if (updated.background?.type === "image") setCustomImage(updated.background);
    } catch (error) {
      log("error", `[CardBackground] Upload failed: ${error}`);
      toast.error(t("profiles.cardBackground.failed"));
    } finally {
      setBusy(false);
    }
  };

  const upload = async () => {
    const path = await open({
      title: t("profiles.cardBackground.upload"),
      multiple: false,
      directory: false,
      filters: [{ name: "Images", extensions: ["png", "jpg", "jpeg", "webp", "gif"] }],
    });
    if (typeof path === "string") await applyImage({ path });
  };

  const addUrl = async () => {
    const trimmed = urlValue.trim();
    try {
      const { protocol } = new URL(trimmed);
      if (protocol !== "http:" && protocol !== "https:") throw new Error("unsupported protocol");
    } catch {
      toast.error(t("profiles.iconPicker.invalidUrl"));
      return;
    }
    setShowUrlInput(false);
    setUrlValue("");
    await applyImage({ iconUrl: trimmed });
  };

  const tile = (background: CardBackground | null, label: string, wide = true) => {
    const active = sameBackground(current, background);
    return (
      <button
        key={label}
        type="button"
        title={label}
        disabled={busy}
        onClick={() => void save(background)}
        className={cn(
          "group relative isolate overflow-hidden rounded-lg border-2 bg-black/20 transition-colors",
          wide ? "aspect-[5/2]" : "aspect-square",
          active ? "" : "border-white/10 hover:border-white/25",
        )}
        style={active ? { borderColor: accent, boxShadow: `0 0 0 2px ${accent}55` } : undefined}
      >
        <div className="absolute inset-0 -z-10">
          {background?.type === "block" ? (
            <img src={blockUrl(background.id) ?? ""} alt="" onLoad={handleIconImgLoad} className="h-full w-full object-cover" />
          ) : (
            <CardBackgroundLayer profile={profile} background={background} accent={accent} />
          )}
        </div>
        {wide && (
          <span className="absolute inset-x-0 bottom-0 bg-gradient-to-t from-black/80 to-transparent px-2 pb-1 pt-4 text-left font-minecraft text-xs normal-case text-white">
            {label}
          </span>
        )}
      </button>
    );
  };

  const section = (title: string, children: React.ReactNode) => (
    <section className="space-y-3">
      <h3 className="font-smallcaps text-base text-white">{title}</h3>
      {children}
    </section>
  );

  return (
    <Modal
      title={t("profiles.cardBackground.title")}
      titleIcon={<Icon icon="solar:gallery-bold" className="w-6 h-6" />}
      onClose={onClose}
      width="lg"
    >
      <div className="p-6 space-y-6">
        <p className="flex items-center gap-2 rounded-lg border border-white/10 bg-white/5 px-3 py-2 font-minecraft text-sm normal-case text-white/70">
          <Icon icon="solar:info-circle-bold" className="h-4 w-4 shrink-0" />
          {t("profiles.cardBackground.hint")}
        </p>
        {section(
          t("profiles.cardBackground.custom"),
          <div className="space-y-3">
          {showUrlInput && (
            <div className="flex items-center gap-2">
              <input
                type="text"
                autoFocus
                value={urlValue}
                onChange={(e) => setUrlValue(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter") void addUrl();
                  if (e.key === "Escape") setShowUrlInput(false);
                }}
                placeholder={t("profiles.iconPicker.addUrlPlaceholder")}
                className="flex-1 bg-black/50 border border-white/10 rounded-lg px-3 py-2 text-white placeholder-white/40 font-minecraft text-sm outline-none focus:border-white/25"
              />
              <Button size="sm" variant="flat" disabled={busy} onClick={() => void addUrl()}>
                {t("profiles.iconPicker.add")}
              </Button>
            </div>
          )}
          <div className="grid grid-cols-3 gap-3">
            <button
              type="button"
              disabled={busy}
              onClick={() => void upload()}
              className="flex aspect-[5/2] flex-col items-center justify-center gap-1 rounded-lg border-2 border-dashed border-white/15 text-white/60 transition-colors hover:border-white/30 hover:text-white"
            >
              <Icon icon="solar:upload-bold" className="h-5 w-5" />
              <span className="font-minecraft text-xs normal-case">{t("profiles.cardBackground.upload")}</span>
            </button>
            <button
              type="button"
              disabled={busy}
              onClick={() => setShowUrlInput((shown) => !shown)}
              className="flex aspect-[5/2] flex-col items-center justify-center gap-1 rounded-lg border-2 border-dashed border-white/15 text-white/60 transition-colors hover:border-white/30 hover:text-white"
            >
              <Icon icon="solar:link-bold" className="h-5 w-5" />
              <span className="font-minecraft text-xs normal-case">{t("profiles.iconPicker.addUrl")}</span>
            </button>
            {customImage && tile(customImage, t("profiles.cardBackground.custom"))}
            {tile({ type: "screenshot" }, t("profiles.cardBackground.screenshot"))}
            {tile(null, t("profiles.cardBackground.auto"))}
          </div>
          </div>,
        )}
        {section(
          t("profiles.cardBackground.patterns"),
          <div className="grid grid-cols-3 gap-3">
            {CARD_PATTERNS.map((_, id) => tile({ type: "pattern", id }, `${t("profiles.cardBackground.pattern")} ${id + 1}`))}
          </div>,
        )}
        {section(
          t("profiles.cardBackground.blocks"),
          <div className="grid grid-cols-8 gap-2">
            {BLOCK_ICONS.map((block) => tile({ type: "block", id: block.id }, block.name, false))}
          </div>,
        )}
      </div>
    </Modal>
  );
}
