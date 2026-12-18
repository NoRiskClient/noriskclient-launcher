import { useState } from "react";
import { useTranslation } from "react-i18next";
import { toast } from "react-hot-toast";
import type { Profile } from "../../../../../types/profile";
import * as ProfileService from "../../../../../services/profile-service";
import { useProfileStore } from "../../../../../store/profile-store";
import { logError } from "../../../../../utils/logging-utils";
import { Modal } from "../../../../ui/Modal";
import { Button } from "../../../../ui/buttons/Button";
import { Icon } from "@iconify/react";
import { ChoiceCard, NoriskLogo, PRODUCTION_PACK_ID, WithoutNoriskCard, useDefaultNoriskPack, usePackPreview } from "../../../NoriskChoice";
import { NoriskPackBar } from "./NoriskPackBar";
import type { NoriskPackDefinition } from "../../../../../types/noriskPacks";
import { useThemeStore } from "../../../../../store/useThemeStore";
import { packGroups, hasHiddenPacks, type PackOption } from "../../../../../utils/pack-listing";
import { packModsFor } from "../../../../../lib/pack-preview-order";

interface NoriskPackDialogProps {
  profile: Profile;
  onClose: () => void;
  onChanged?: () => void;
}

const FEATURED_ICONS: Record<string, string> = {
  "nrc-mini": "solar:users-group-rounded-bold",
};
const FEATURED_HINT_KEYS: Record<string, string> = {
  [PRODUCTION_PACK_ID]: "profiles.wizard.nrcWithHint",
  "nrc-mini": "profiles.v3.noriskPack.miniHint",
};

export function NoriskPackDialog({ profile, onClose, onChanged }: NoriskPackDialogProps) {
  const { t } = useTranslation();
  const { fetchProfiles } = useProfileStore();
  const { packId: defaultPackId, packs, loading } = useDefaultNoriskPack();
  const currentPackId = profile.selected_norisk_pack_id ?? null;
  const [wantsNorisk, setWantsNorisk] = useState(currentPackId !== null);
  const [chosenPackId, setChosenPackId] = useState<string | null>(currentPackId);
  const [saving, setSaving] = useState(false);
  const [showHidden, setShowHidden] = useState(false);
  const accent = useThemeStore((state) => state.accentColor.value);
  const packId = chosenPackId ?? defaultPackId;
  const groups = packGroups(packs, packId, showHidden);
  const hasHidden = hasHiddenPacks(packs, packId);
  const featured = groups.find((group) => group.category === "")?.items ?? [];
  const others = groups.filter((group) => group.category !== "");
  const otherSelected = wantsNorisk && others.some((group) => group.items.some((option) => option.id === packId));
  const [showOthers, setShowOthers] = useState(otherSelected);

  const choosePack = (id: string) => {
    setWantsNorisk(true);
    setChosenPackId(id);
  };
  const modCount = (id: string) => packModsFor(packs[id]?.mods ?? [], profile.game_version, profile.loader).length;

  const save = async () => {
    const nextPackId = wantsNorisk ? packId : null;
    if (nextPackId === currentPackId) return onClose();
    setSaving(true);
    try {
      await ProfileService.patchProfile(profile.id, { selected_norisk_pack_id: nextPackId });
      await fetchProfiles();
      onChanged?.();
      onClose();
    } catch (err) {
      logError(`[V3] Failed to switch NoRisk pack: ${err}`);
      toast.error(t("profiles.v3.pack.switchFailed"));
      setSaving(false);
    }
  };

  return (
    <Modal
      title={t("profiles.v3.noriskPack.dialogTitle")}
      onClose={onClose}
      width="lg"
      footer={
        <div className="flex items-center justify-end gap-3">
          <Button variant="secondary" size="md" className="text-sm" onClick={onClose}>
            {t("common.cancel")}
          </Button>
          <Button size="md" className="min-w-[180px] text-sm" onClick={save} disabled={saving || (wantsNorisk && loading)}>
            {t("common.save")}
          </Button>
        </div>
      }
    >
      <div className="custom-scrollbar scrollbar-reserved flex h-[480px] flex-col gap-4 overflow-y-auto py-6 pl-6 pr-4">
        <div className="flex flex-col gap-3">
          {featured.map((option) => (
            <FeaturedPack
              key={option.id}
              option={option}
              pack={packs[option.id]}
              profile={profile}
              recommended={option.id === PRODUCTION_PACK_ID}
              selected={wantsNorisk && packId === option.id}
              onSelect={() => choosePack(option.id)}
            />
          ))}
          <WithoutNoriskCard loader={profile.loader} selected={!wantsNorisk} onSelect={() => setWantsNorisk(false)} />
        </div>

        {others.length > 0 && (
          <div className="flex flex-col gap-1">
            <button
              type="button"
              onClick={() => setShowOthers((value) => !value)}
              className="flex items-center gap-2 self-start rounded-md px-1 py-1 font-minecraft text-sm text-white/45 hover:text-white"
            >
              <Icon icon="solar:alt-arrow-down-linear" className={`h-4 w-4 ${showOthers ? "rotate-180" : ""}`} />
              {t("profiles.v3.noriskPack.morePacks")}
            </button>
            {showOthers && (
              <div className="flex flex-col gap-1">
                <p className="flex items-start gap-2 px-2 pt-1 font-sans text-xs text-amber-300/90">
                  <Icon icon="solar:danger-triangle-bold" className="mt-0.5 h-4 w-4 flex-shrink-0" />
                  {t("profiles.v3.noriskPack.experimentalWarning")}
                </p>
                {others.map((group) => (
                  <div key={group.category} className="flex flex-col">
                    <p className="px-2 pb-1 pt-3 font-minecraft text-xs uppercase tracking-wide text-white/30">{group.category}</p>
                    {group.items.map((option) => (
                      <CompactRow
                        key={option.id}
                        option={option}
                        description={packs[option.id]?.description}
                        modCount={modCount(option.id)}
                        selected={wantsNorisk && packId === option.id}
                        accent={accent}
                        onSelect={() => choosePack(option.id)}
                      />
                    ))}
                  </div>
                ))}
                {(hasHidden || showHidden) && (
                  <button
                    type="button"
                    onClick={() => setShowHidden((value) => !value)}
                    className="self-start px-2 pt-2 font-minecraft text-xs text-white/35 hover:text-white"
                  >
                    {showHidden ? t("profiles.v3.pack.showLess") : t("profiles.v3.pack.showMore")}
                  </button>
                )}
              </div>
            )}
          </div>
        )}
      </div>
    </Modal>
  );
}

interface FeaturedPackProps {
  option: PackOption;
  pack: NoriskPackDefinition | undefined;
  profile: Profile;
  recommended: boolean;
  selected: boolean;
  onSelect: () => void;
}

function FeaturedPack({ option, pack, profile, recommended, selected, onSelect }: FeaturedPackProps) {
  const { t } = useTranslation();
  const preview = usePackPreview(pack, profile.game_version, profile.loader);
  const hintKey = FEATURED_HINT_KEYS[option.id];
  return (
    <ChoiceCard
      icon={option.id === PRODUCTION_PACK_ID ? <NoriskLogo /> : <Icon icon={FEATURED_ICONS[option.id] ?? "solar:shield-check-bold"} className="h-10 w-10" />}
      title={option.label}
      hint={hintKey ? t(hintKey) : pack?.description}
      badge={recommended ? t("profiles.wizard.nrcRecommended") : undefined}
      selected={selected}
      onSelect={onSelect}
    >
      {preview.count > 1 && (
        <NoriskPackBar packSelected loading={false} iconUrls={preview.iconUrls} count={preview.count} countLabelKey="profiles.wizard.nrcModCount" />
      )}
    </ChoiceCard>
  );
}

interface CompactRowProps {
  option: PackOption;
  description?: string;
  modCount: number;
  selected: boolean;
  accent: string;
  onSelect: () => void;
}

function CompactRow({ option, description, modCount, selected, accent, onSelect }: CompactRowProps) {
  const { t } = useTranslation();
  return (
    <button
      type="button"
      onClick={onSelect}
      aria-pressed={selected}
      style={selected ? { background: `${accent}26`, borderColor: accent } : undefined}
      className={`flex items-center gap-3 rounded-md border-l-2 px-3 py-2 text-left ${
        selected ? "" : "border-transparent hover:bg-white/5"
      }`}
    >
      {option.hidden && <Icon icon="solar:test-tube-bold" className="h-4 w-4 flex-shrink-0 text-white/35" />}
      <span className="flex-shrink-0 font-minecraft text-sm text-white">{option.label}</span>
      {description && <span className="min-w-0 flex-1 truncate font-minecraft text-xs text-white/35">{description}</span>}
      {modCount > 0 && <span className="ml-auto flex-shrink-0 font-minecraft text-xs text-white/35">{t("profiles.wizard.nrcModCount", { count: modCount })}</span>}
    </button>
  );
}
