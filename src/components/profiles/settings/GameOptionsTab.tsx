import { useEffect } from "react";
import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";

import type { GameOptionsEditor } from "../../../hooks/useGameOptions";
import { useGameOptionsUsage } from "../../../hooks/useGameOptionsUsage";
import type { GameOptionsUsage } from "../../../types/gameOptions";
import { shortenNames } from "../../../utils/game-options";
import { GameOptionsList } from "./GameOptionsList";
import { Section, SectionButton } from "./SettingsSection";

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

function OptionsContent({ editor, usage }: { editor: GameOptionsEditor; usage: GameOptionsUsage | null }) {
  const { t } = useTranslation();
  const { state, reload, edit } = editor;

  if (!usage || state.status === "loading") {
    return (
      <div className="flex items-center justify-center gap-2 py-8 font-minecraft text-sm text-white/50">
        <Icon icon="svg-spinners:ring-resize" className="h-4 w-4" />
        {t("common.loading")}
      </div>
    );
  }

  if (state.status === "missing") {
    return (
      <OptionsMessage
        icon="solar:info-circle-bold"
        title={t("profiles.settings.gameOptions.missing")}
        detail={t("profiles.settings.gameOptions.missingHint")}
        onReload={reload}
      />
    );
  }

  if (state.status === "error") {
    return (
      <OptionsMessage
        icon="solar:danger-triangle-bold"
        title={t("profiles.settings.gameOptions.loadError")}
        detail={state.message}
        onReload={reload}
      />
    );
  }

  return (
    <>
      {usage.sharedWith.length > 0 && <SharedNote profiles={usage.sharedWith} />}
      <GameOptionsList options={state.options} onEdit={edit} />
    </>
  );
}

export function GameOptionsTab({ profileId, editor }: { profileId: string; editor: GameOptionsEditor }) {
  const { t } = useTranslation();
  const usage = useGameOptionsUsage(profileId);
  const inUse = usage?.inUse ?? false;
  const { reload } = editor;

  useEffect(() => {
    if (!inUse) void reload();
  }, [inUse, reload]);

  if (inUse) {
    return (
      <Section
        title={t("profiles.settings.gameOptions.inUse")}
        description={t("profiles.settings.gameOptions.inUseHint")}
      >
        <Icon icon="solar:lock-bold" className="mx-auto h-10 w-10 text-white/30" />
      </Section>
    );
  }

  return (
    <Section title={t("profiles.settings.gameOptions")} description={t("profiles.settings.gameOptions.description")}>
      <OptionsContent editor={editor} usage={usage} />
    </Section>
  );
}
