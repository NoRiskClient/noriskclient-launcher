import { memo, useEffect, useMemo, useState } from "react";
import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";

import type { GameOptionsEditor } from "../../../hooks/useGameOptions";
import type { GameOption } from "../../../types/gameOptions";
import { filterOptions, isReadOnlyOption } from "../../../utils/game-options";
import { SearchStyleInput } from "../../ui/Input";
import { useSettingsSearch } from "../../ui/settings/SettingsSearchContext";
import { Section, SectionButton } from "./SettingsSection";

interface OptionRowProps {
  option: GameOption;
  onEdit: (key: string, value: string) => void;
}

const OptionRow = memo(function OptionRow({ option, onEdit }: OptionRowProps) {
  const readOnly = isReadOnlyOption(option.key);
  return (
    <label className="flex items-center gap-4 border-b border-white/10 py-2 last:border-b-0">
      <span className="min-w-0 flex-1 break-words font-minecraft text-sm text-white/80">{option.key}</span>
      <div className={readOnly ? "w-1/2 shrink-0 opacity-50" : "w-1/2 shrink-0"}>
        <SearchStyleInput
          value={option.value}
          placeholder=""
          disabled={readOnly}
          onChange={(event) => onEdit(option.key, event.target.value)}
          className="text-sm"
        />
      </div>
    </label>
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

function OptionsList({ options, onEdit }: { options: GameOption[]; onEdit: OptionRowProps["onEdit"] }) {
  const { t } = useTranslation();
  const settingsQuery = useSettingsSearch();
  const [query, setQuery] = useState("");
  const visible = useMemo(() => filterOptions(options, settingsQuery, query), [options, settingsQuery, query]);

  return (
    <div className="space-y-3">
      <SearchStyleInput
        icon="solar:magnifer-bold"
        value={query}
        placeholder={t("profiles.settings.gameOptions.search")}
        onChange={(event) => setQuery(event.target.value)}
        className="text-sm"
      />
      {visible.length === 0 ? (
        <p className="py-6 text-center font-minecraft text-sm text-white/50">
          {t("profiles.settings.gameOptions.noResults")}
        </p>
      ) : (
        <div>
          {visible.map((option) => (
            <OptionRow key={option.key} option={option} onEdit={onEdit} />
          ))}
        </div>
      )}
    </div>
  );
}

export function GameOptionsTab({ state, reload, edit }: GameOptionsEditor) {
  const { t } = useTranslation();

  useEffect(() => {
    void reload();
  }, [reload]);

  return (
    <Section title={t("profiles.settings.gameOptions")} description={t("profiles.settings.gameOptions.description")}>
      {state.status === "loading" && (
        <div className="flex items-center justify-center gap-2 py-8 font-minecraft text-sm text-white/50">
          <Icon icon="svg-spinners:ring-resize" className="h-4 w-4" />
          {t("common.loading")}
        </div>
      )}
      {state.status === "missing" && (
        <OptionsMessage
          icon="solar:info-circle-bold"
          title={t("profiles.settings.gameOptions.missing")}
          detail={t("profiles.settings.gameOptions.missingHint")}
          onReload={reload}
        />
      )}
      {state.status === "error" && (
        <OptionsMessage
          icon="solar:danger-triangle-bold"
          title={t("profiles.settings.gameOptions.loadError")}
          detail={state.message}
          onReload={reload}
        />
      )}
      {state.status === "ready" && <OptionsList options={state.options} onEdit={edit} />}
    </Section>
  );
}
