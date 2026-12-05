import { Icon } from "@iconify/react";
import { useThemeStore } from "../../store/useThemeStore";
import { withAlpha } from "../../lib/color";

export function McRealNotice({ icon, title, body }: { icon: string; title: string; body: string }) {
  const accent = useThemeStore((s) => s.accentColor.value);
  return (
    <div
      className="themed-radius flex items-start gap-3 p-3"
      style={{ backgroundColor: withAlpha(accent, 0.1), border: `1px solid ${withAlpha(accent, 0.22)}` }}
    >
      <span className="fw-accent mt-0.5">
        <Icon icon={icon} className="h-6 w-6" />
      </span>
      <div className="min-w-0">
        <p className="fw-name fw-ink">{title}</p>
        <p className="fw-meta fw-faint mt-0.5">{body}</p>
      </div>
    </div>
  );
}
