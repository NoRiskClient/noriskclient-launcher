import { memo, useCallback, useEffect, useMemo, useState } from "react";
import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";

import type { GameOptionsEditor } from "../../../hooks/useGameOptions";
import { useGameOptionsUsage } from "../../../hooks/useGameOptionsUsage";
import { useLatest } from "../../../hooks/useLatest";
import { cn } from "../../../lib/utils";
import { useThemeStore } from "../../../store/useThemeStore";
import type { GameOption } from "../../../types/gameOptions";
import { OPTION_GROUPS, optionGroup, readableOptionName, type OptionGroup } from "../../../utils/game-option-catalog";
import { filterOptions, isReadOnlyOption, shortenNames } from "../../../utils/game-options";
import { clashingKeybinds } from "../../../utils/keybinds";
import { SearchStyleInput } from "../../ui/Input";
import { useSettingsSearch } from "../../ui/settings/SettingsSearchContext";
import { GameOptionControl } from "./GameOptionControl";
import { Chip, FILTER_CHIP_CLASS, Section, SectionButton } from "./SettingsSection";

const COLLATOR = new Intl.Collator(undefined, { numeric: true });

interface OptionRowProps {
  option: GameOption;
  label: string;
  usedBy?: string;
  onEdit: (key: string, value: string) => void;
}

const OptionRow = memo(function OptionRow({ option, label, usedBy, onEdit }: OptionRowProps) {
  const { t } = useTranslation();
  return (
    <div
      role="group"
      aria-label={label}
      className={cn(
        "flex min-h-[3.5rem] items-center gap-4 border-b border-white/10 py-2 last:border-b-0",
        isReadOnlyOption(option.key) && "opacity-50",
      )}
    >
      <span title={option.key} className="min-w-0 flex-1 break-words font-minecraft text-sm text-white/80">
        {label}
        {usedBy && (
          <span className="mt-0.5 block text-xs text-amber-300">
            {t("profiles.settings.gameOptions.keybinds.alsoUsedBy", { names: usedBy })}
          </span>
        )}
      </span>
      <div className="flex w-1/2 shrink-0 justify-end">
        <GameOptionControl option={option} label={label} onEdit={onEdit} />
      </div>
    </div>
  );
});

function OptionsMessage({
  icon,
  title,
  detail,
  onReload,
}: {
  icon: string;
  title: string;
  detail: string;
  onReload: () => void;
}) {
  const { t } = useTranslation();
  return (
    <div className="flex flex-col items-center gap-3 py-8 text-center">
      <Icon icon={icon} className="h-10 w-10 text-white/30" />
      <div className="space-y-1">
        <p className="font-minecraft text-base text-white">{title}</p>
        <p className="break-words font-minecraft text-xs text-white/50">{detail}</p>
      </div>
      <SectionButton icon="solar:refresh-bold" onClick={onReload}>
        {t("common.refresh")}
      </SectionButton>
    </div>
  );
}

function useOptionLabel() {
  const { t } = useTranslation();
  return useCallback(
    (key: string) => t(`profiles.settings.gameOptions.names.${key}`, { defaultValue: readableOptionName(key) }),
    [t],
  );
}

function OptionsList({ options, onEdit }: { options: GameOption[]; onEdit: OptionRowProps["onEdit"] }) {
  const { t } = useTranslation();
  const label = useOptionLabel();
  const accent = useThemeStore((state) => state.accentColor.value);
  const settingsQuery = useSettingsSearch();
  const [query, setQuery] = useState("");
  const [selectedGroup, setSelectedGroup] = useState<OptionGroup | null>(null);
  const latestOptions = useLatest(options);

  const matches = useMemo(
    () => new Set(filterOptions(latestOptions.current, label, settingsQuery, query).map(({ key }) => key)),
    [latestOptions, options.length, label, settingsQuery, query],
  );

  const clashes = useMemo(() => clashingKeybinds(options), [options]);

  const groups = useMemo(
    () =>
      OPTION_GROUPS.map((group) => ({
        group,
        rows: options
          .filter(({ key }) => optionGroup(key) === group)
          .map((option) => ({ option, label: label(option.key) }))
          .sort((a, b) => COLLATOR.compare(a.label, b.label)),
      })).filter(({ rows }) => rows.length > 0),
    [options, label],
  );

  const visible = groups
    .filter(({ group }) => selectedGroup === null || group === selectedGroup)
    .map(({ group, rows }) => ({ group, rows: rows.filter(({ option }) => matches.has(option.key)) }))
    .filter(({ rows }) => rows.length > 0);

  const groupChip = (group: OptionGroup | null) => (
    <Chip
      key={group ?? "all"}
      active={selectedGroup === group}
      accent={accent}
      onClick={() => setSelectedGroup(group)}
      className={FILTER_CHIP_CLASS}
    >
      {t(`profiles.settings.gameOptions.groups.${group ?? "all"}`)}
    </Chip>
  );

  return (
    <div className="space-y-3">
      <SearchStyleInput
        icon="solar:magnifer-bold"
        value={query}
        placeholder={t("profiles.settings.gameOptions.search")}
        onChange={(event) => setQuery(event.target.value)}
        className="text-sm"
      />
      <div className="flex flex-wrap gap-1.5">
        {groupChip(null)}
        {groups.map(({ group }) => groupChip(group))}
      </div>
      {visible.length === 0 && (
        <p className="py-6 text-center font-minecraft text-sm text-white/50">
          {t("profiles.settings.gameOptions.noResults")}
        </p>
      )}
      {visible.map(({ group, rows }) => (
        <div key={group} className="pt-2">
          <h4 className="font-smallcaps text-base text-white">{t(`profiles.settings.gameOptions.groups.${group}`)}</h4>
          {rows.map((row) => (
            <OptionRow
              key={row.option.key}
              option={row.option}
              label={row.label}
              usedBy={clashes.get(row.option.key)?.map(label).join(", ")}
              onEdit={onEdit}
            />
          ))}
        </div>
      ))}
    </div>
  );
}

function SharedNote({ profiles }: { profiles: string[] }) {
  const { t } = useTranslation();
  const { names, more } = shortenNames(profiles);
  return (
    <div className="mb-3 flex items-start gap-2 rounded-md border border-amber-300/30 bg-amber-300/10 p-3">
      <Icon icon="solar:info-circle-bold" className="mt-0.5 h-4 w-4 shrink-0 text-amber-300" />
      <p title={profiles.join(", ")} className="min-w-0 break-words font-minecraft text-xs text-white/80">
        {more > 0
          ? t("profiles.settings.gameOptions.sharedWithMore", { names, more })
          : t("profiles.settings.gameOptions.sharedWith", { names })}
      </p>
    </div>
  );
}

export function GameOptionsTab({ profileId, state, reload, edit }: GameOptionsEditor & { profileId: string }) {
  const { t } = useTranslation();
  const usage = useGameOptionsUsage(profileId, reload);

  useEffect(() => {
    void reload();
  }, [reload]);

  if (usage?.inUse) {
    return (
      <Section
        title={t("profiles.settings.gameOptions.inUse")}
        description={t("profiles.settings.gameOptions.inUseHint")}
      >
        <Icon icon="solar:lock-bold" className="mx-auto h-10 w-10 text-white/30" />
      </Section>
    );
  }

  const loading = state.status === "loading" || !usage;

  return (
    <Section title={t("profiles.settings.gameOptions")} description={t("profiles.settings.gameOptions.description")}>
      {loading && (
        <div className="flex items-center justify-center gap-2 py-8 font-minecraft text-sm text-white/50">
          <Icon icon="svg-spinners:ring-resize" className="h-4 w-4" />
          {t("common.loading")}
        </div>
      )}
      {!loading && state.status === "missing" && (
        <OptionsMessage
          icon="solar:info-circle-bold"
          title={t("profiles.settings.gameOptions.missing")}
          detail={t("profiles.settings.gameOptions.missingHint")}
          onReload={reload}
        />
      )}
      {!loading && state.status === "error" && (
        <OptionsMessage
          icon="solar:danger-triangle-bold"
          title={t("profiles.settings.gameOptions.loadError")}
          detail={state.message}
          onReload={reload}
        />
      )}
      {!loading && state.status === "ready" && (
        <>
          {usage.sharedWith.length > 0 && <SharedNote profiles={usage.sharedWith} />}
          <OptionsList options={state.options} onEdit={edit} />
        </>
      )}
    </Section>
  );
}
