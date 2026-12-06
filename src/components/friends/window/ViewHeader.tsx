import type { ReactNode } from "react";
import { Icon } from "@iconify/react";
import { BackButton } from "./BackButton";

export function ViewHeader({ icon, title, children }: { icon: string; title: string; children?: ReactNode }) {
  return (
    <header className="fw-line-b flex h-14 shrink-0 items-center gap-3 px-5">
      <BackButton />
      <Icon icon={icon} className="fw-accent h-4 w-4" />
      <h2 className="fw-name-lg fw-ink">{title}</h2>
      {children}
    </header>
  );
}
