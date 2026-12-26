import { Icon } from "@iconify/react";

import { Button } from "../../ui/buttons/Button";
import { cn } from "../../../lib/utils";
import { STICKERS } from "./stickers";
import type { Translate } from "./shared";

export function StickerPanel({
  disabled,
  onPick,
  onOwn,
  t,
}: {
  disabled: boolean;
  onPick: (name: string) => void;
  onOwn: () => void;
  t: Translate;
}) {
  return (
    <section aria-label={t("clips.editor.stickers")} className="flex flex-col gap-3 border-t border-white/10 pt-4">
      <span className="font-minecraft text-xs uppercase tracking-wider text-white/50">
        {t("clips.editor.stickers")}
      </span>
      <div className="grid grid-cols-4 gap-1.5">
        {STICKERS.map((name) => (
          <button
            key={name}
            type="button"
            title={t(`clips.editor.sticker.${name}`)}
            aria-label={t(`clips.editor.sticker.${name}`)}
            disabled={disabled}
            onClick={() => onPick(name)}
            className={cn(
              "flex aspect-square items-center justify-center rounded border border-white/10 bg-black/30 p-1.5 transition-colors",
              disabled ? "cursor-not-allowed opacity-40" : "hover:border-white/20 hover:bg-white/10",
            )}
          >
            <img src={`/stickers/${name}.svg`} alt="" draggable={false} className="pointer-events-none h-full w-full" />
          </button>
        ))}
      </div>
      <Button
        variant="secondary"
        size="sm"
        onClick={onOwn}
        disabled={disabled}
        icon={<Icon icon="solar:gallery-add-bold" className="h-4 w-4" />}
      >
        {t("clips.editor.stickers.own")}
      </Button>
      <p className="font-minecraft text-xs leading-relaxed text-white/40">{t("clips.editor.stickers.hint")}</p>
    </section>
  );
}
