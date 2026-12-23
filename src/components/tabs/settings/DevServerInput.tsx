import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { isUsualDevServer, normalizeDevServer } from "../../../lib/dev-server";
import { SearchStyleInput } from "../../ui/Input";

interface DevServerInputProps {
  value: string | null;
  onCommit: (host: string | null) => void;
  disabled?: boolean;
}

export function DevServerInput({ value, onCommit, disabled }: DevServerInputProps) {
  const { t } = useTranslation();
  const [draft, setDraft] = useState(value ?? "");

  useEffect(() => setDraft(value ?? ""), [value]);

  const isEmpty = draft.trim() === "";
  const host = normalizeDevServer(draft);
  const isInvalid = !isEmpty && !host;

  const commit = () => {
    if (isInvalid) return;
    setDraft(host ?? "");
    if (host !== value) onCommit(host);
  };

  return (
    <div className="py-3" onBlur={commit}>
      <SearchStyleInput
        value={draft}
        placeholder="noriskclient.dev"
        aria-label={t("settings.dev_server")}
        onChange={(event) => setDraft(event.target.value)}
        onKeyDown={(event) => {
          if (event.key === "Enter") event.currentTarget.blur();
        }}
        error={isInvalid ? t("settings.dev_server.invalid") : undefined}
        disabled={disabled}
        className="text-sm"
      />
      {host && !isUsualDevServer(host) && (
        <p className="mt-1 text-sm text-yellow-400 font-smallcaps">{t("settings.dev_server.unusual")}</p>
      )}
    </div>
  );
}
