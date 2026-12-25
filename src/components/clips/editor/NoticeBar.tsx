import type { ReactNode } from "react";
import { Icon } from "@iconify/react";

import { ClipIconButton } from "../ClipIconButton";
import type { Translate } from "./shared";

export function NoticeBar({
  icon,
  color,
  text,
  onDismiss,
  children,
  t,
}: {
  icon: string;
  color: string;
  text: string;
  onDismiss: () => void;
  children: ReactNode;
  t: Translate;
}) {
  return (
    <div
      role="status"
      className="mx-1.5 mt-1.5 flex shrink-0 items-center gap-3 rounded-[var(--border-radius)] border border-white/10 bg-black/30 px-3 py-1.5"
    >
      <Icon icon={icon} className="h-4 w-4 shrink-0" style={{ color }} />
      <span className="min-w-0 flex-1 truncate font-minecraft text-xs text-white/80">{text}</span>
      <div className="flex shrink-0 items-center gap-2">
        {children}
        <ClipIconButton icon="mdi:close" label={t("common.close")} onClick={onDismiss} />
      </div>
    </div>
  );
}
