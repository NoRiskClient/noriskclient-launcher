import type { ReactNode } from "react";
import { Icon } from "@iconify/react";
import { isMobile } from "../../../lib/platform";
import { BackButton } from "./BackButton";

export function ViewHeader({ icon, title, children }: { icon: string; title: string; children?: ReactNode }) {
  return (
    <header className="fw-line-b flex h-14 shrink-0 items-center gap-3 px-5">
      <BackButton />
      {!isMobile && <Icon icon={icon} className="fw-accent h-4 w-4 shrink-0" />}
      <h2 className="fw-name-lg fw-ink min-w-0 truncate">{title}</h2>
      {children}
    </header>
  );
}
