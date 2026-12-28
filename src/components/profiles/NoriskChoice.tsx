import { useEffect, type ReactNode } from "react";
import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";
import { useThemeStore } from "../../store/useThemeStore";
import { usePacks } from "../../hooks/usePacks";
import { useProjectIcons, type ProjectIconRef } from "../../hooks/useProjectIcons";
import { useIconCacheStore } from "../../store/icon-cache-store";
import { ownModuleIcon, packModsFor, sortByPreviewRank } from "../../lib/pack-preview-order";
import { NoriskPackBar } from "./v3/tabs/local-content/NoriskPackBar";
import { TagBadge } from "../ui/TagBadge";
import { loaderIconSrc, loaderLabel } from "../../lib/loader-icons";
import type { NoriskModEntryDefinition, NoriskPackDefinition } from "../../types/noriskPacks";

export const PRODUCTION_PACK_ID = "norisk-prod";

function modName(mod: NoriskModEntryDefinition): string {
  return mod.displayName || mod.id;
}

function modrinthIconRef(mod: NoriskModEntryDefinition): ProjectIconRef[] {
  return mod.source.type === "modrinth" ? [{ platform: "modrinth", projectId: mod.source.projectId }] : [];
}

export function useDefaultNoriskPack() {
  const { packs, loading } = usePacks();
  const packId = packs[PRODUCTION_PACK_ID] ? PRODUCTION_PACK_ID : Object.keys(packs)[0] ?? null;
  return { packId, packs, loading };
}

export function usePackPreview(pack: NoriskPackDefinition | undefined, minecraftVersion: string, loader: string) {
  const packMods = sortByPreviewRank(packModsFor(pack?.mods ?? [], minecraftVersion, loader), modName);
  const modrinthIcons = useIconCacheStore((state) => state.modrinthIcons);
  useProjectIcons(packMods.flatMap(modrinthIconRef));
  const iconUrls = packMods.map((mod) =>
    mod.source.type === "modrinth" ? modrinthIcons[mod.source.projectId] ?? null : ownModuleIcon(mod.id),
  );
  return { count: packMods.length, iconUrls };
}

export function NoriskPackPrefetch({ minecraftVersion, loader }: { minecraftVersion: string; loader: string }) {
  const { packId, packs } = useDefaultNoriskPack();
  const { iconUrls } = usePackPreview(packId ? packs[packId] : undefined, minecraftVersion, loader);
  const urlKey = iconUrls.filter(Boolean).join("|");
  useEffect(() => {
    if (!urlKey) return;
    for (const url of urlKey.split("|")) new Image().src = url;
  }, [urlKey]);
  return null;
}

interface ChoiceCardProps {
  icon: ReactNode;
  title: string;
  hint?: string;
  badge?: string;
  selected: boolean;
  onSelect: () => void;
  children?: ReactNode;
}

export function ChoiceCard({ icon, title, hint, badge, selected, onSelect, children }: ChoiceCardProps) {
  const accent = useThemeStore((state) => state.accentColor.value);
  return (
    <button
      type="button"
      onClick={onSelect}
      aria-pressed={selected}
      style={selected ? { background: `linear-gradient(135deg, ${accent}55, ${accent}1a)`, borderColor: accent } : undefined}
      className={`flex flex-col justify-center gap-3 rounded-xl border-2 p-5 text-left ${
        selected ? "" : "border-white/10 bg-white/5 hover:border-white/25"
      }`}
    >
      <div className="flex items-center gap-4">
        <div className={`flex h-12 w-12 flex-shrink-0 items-center justify-center ${selected ? "text-white" : "text-white/35"}`}>{icon}</div>
        <div className="min-w-0 flex-1 space-y-1">
          <p className="font-minecraft text-xl text-white">{title}</p>
          {hint && <p className="font-minecraft text-sm text-white/60">{hint}</p>}
        </div>
        {badge && (
          <TagBadge
            size="sm"
            className="flex-shrink-0 self-start"
            iconElement={<Icon icon="solar:star-bold" className="h-3.5 w-3.5 text-yellow-400" />}
          >
            {badge}
          </TagBadge>
        )}
      </div>
      {children}
    </button>
  );
}

export function NoriskLogo() {
  return <img src="/logo.png" alt="" className="h-12 w-12 object-contain" draggable={false} />;
}

export function WithoutNoriskCard({ loader, selected, onSelect }: { loader: string; selected: boolean; onSelect: () => void }) {
  const { t } = useTranslation();
  return (
    <ChoiceCard
      icon={<img src={loaderIconSrc(loader)} alt="" className="h-12 w-12 object-contain" style={{ imageRendering: "pixelated" }} draggable={false} />}
      title={t("profiles.wizard.nrcWithoutTitle", { loader: loaderLabel(loader) })}
      hint={t("profiles.wizard.nrcWithoutHint")}
      selected={selected}
      onSelect={onSelect}
    />
  );
}

interface NoriskChoiceProps {
  minecraftVersion: string;
  loader: string;
  selected: boolean;
  onSelectedChange: (selected: boolean) => void;
  compatible: boolean;
}

export function NoriskChoice({ minecraftVersion, loader, selected, onSelectedChange, compatible }: NoriskChoiceProps) {
  const { t } = useTranslation();
  const { packId, packs, loading } = useDefaultNoriskPack();
  const preview = usePackPreview(packId ? packs[packId] : undefined, minecraftVersion, loader);

  return (
    <div className="grid auto-rows-fr gap-3">
      <ChoiceCard
        icon={<NoriskLogo />}
        title={t("profiles.wizard.nrcWithTitle")}
        hint={compatible ? t("profiles.wizard.nrcWithHint") : t("profiles.wizard.nrcIncompatibleWarning")}
        badge={compatible ? t("profiles.wizard.nrcRecommended") : undefined}
        selected={selected}
        onSelect={() => onSelectedChange(true)}
      >
        {!compatible && (
          <p className="pl-16 font-sans text-xs text-white/35">{t("profiles.wizard.nrcSupportSoon")}</p>
        )}
        {preview.count > 0 && (
          <NoriskPackBar packSelected loading={loading} iconUrls={preview.iconUrls} count={preview.count} countLabelKey="profiles.wizard.nrcModCount" />
        )}
      </ChoiceCard>
      <WithoutNoriskCard loader={loader} selected={!selected} onSelect={() => onSelectedChange(false)} />
    </div>
  );
}
