import type { ReactNode } from "react";
import { Icon } from "@iconify/react";

import { Button } from "../../ui/buttons/Button";
import { RangeSlider } from "../../ui/RangeSlider";
import { ClipIconButton } from "../ClipIconButton";
import { MAX_FADE_SECONDS, songLength, type MusicStretch, type Song } from "./music";
import { Lane } from "./Timeline";
import { formatTime, type TimeView, type Translate } from "./shared";

const LONGEST_UNKNOWN_SONG = 600;

function Setting({ label, value, children }: { label: string; value: string; children: ReactNode }) {
  return (
    <div className="flex flex-col gap-2">
      <div className="flex items-baseline justify-between gap-2">
        <span className="min-w-0 font-minecraft text-xs uppercase tracking-wider text-white/50">{label}</span>
        <span className="shrink-0 font-minecraft text-xs tabular-nums text-white">{value}</span>
      </div>
      {children}
    </div>
  );
}

function Warning({ children }: { children: ReactNode }) {
  return (
    <p className="flex items-start gap-1.5 font-minecraft text-xs leading-snug text-amber-300">
      <Icon icon="solar:danger-triangle-bold" className="mt-px h-3.5 w-3.5 shrink-0" />
      <span className="min-w-0">{children}</span>
    </p>
  );
}

export function MusicPanel({
  song,
  missing,
  unplayable,
  length,
  seconds,
  gif,
  color,
  disabled,
  onPick,
  onChange,
  onRemove,
  t,
}: {
  song: Song | null;
  missing: boolean;
  unplayable: boolean;
  length: number | null;
  seconds: number;
  gif: boolean;
  color: string;
  disabled: boolean;
  onPick: () => void;
  onChange: (patch: Partial<Song>) => void;
  onRemove: () => void;
  t: Translate;
}) {
  const latest = Math.max(1, Math.floor((length ?? LONGEST_UNKNOWN_SONG) - 1));
  const short = song !== null && length !== null && length - song.fromSeconds < seconds - 0.1;
  const slider = { size: "sm" as const, showValue: false, disabled };

  return (
    <section aria-label={t("clips.editor.music")} className="flex flex-col gap-4 border-t border-white/10 pt-4">
      <p className="font-minecraft text-xs leading-relaxed text-white/50">{t("clips.editor.music.hint")}</p>

      {song === null ? (
        <Button
          variant="secondary"
          size="sm"
          onClick={onPick}
          disabled={disabled}
          icon={<Icon icon="solar:music-note-bold" className="h-4 w-4" />}
        >
          {t("clips.editor.music.add")}
        </Button>
      ) : (
        <>
          <div className="flex items-center gap-2 rounded border border-white/20 bg-white/10 px-3 py-2">
            <Icon icon="solar:music-note-bold" className="h-4 w-4 shrink-0" style={{ color }} />
            <span title={song.label} className="min-w-0 flex-1 truncate font-minecraft text-sm text-white">
              {song.label || t("clips.editor.music")}
            </span>
            <ClipIconButton
              icon="solar:folder-with-files-bold"
              label={t("clips.editor.music.replace")}
              onClick={onPick}
              disabled={disabled}
            />
            <ClipIconButton
              icon="solar:trash-bin-trash-bold"
              label={t("clips.editor.music.remove")}
              tone="danger"
              onClick={onRemove}
              disabled={disabled}
            />
          </div>

          {missing && <Warning>{t("clips.editor.media.song_gone")}</Warning>}
          {!missing && unplayable && <Warning>{t("clips.editor.music.no_preview")}</Warning>}
          {gif && <Warning>{t("clips.editor.music.gif")}</Warning>}

          <Setting label={t("clips.editor.music.volume")} value={`${song.volume} %`}>
            <RangeSlider
              {...slider}
              value={song.volume}
              onChange={(volume) => onChange({ volume: Math.round(volume) })}
              min={0}
              max={100}
              step={1}
              label={t("clips.editor.music.volume")}
            />
          </Setting>
          <Setting label={t("clips.editor.music.from")} value={formatTime(song.fromSeconds)}>
            <RangeSlider
              {...slider}
              value={Math.min(song.fromSeconds, latest)}
              onChange={(from) => onChange({ fromSeconds: Number(from.toFixed(1)) })}
              min={0}
              max={latest}
              step={0.1}
              label={t("clips.editor.music.from")}
            />
          </Setting>
          <Setting label={t("clips.editor.music.fade")} value={`${song.fadeSeconds.toFixed(1)} s`}>
            <RangeSlider
              {...slider}
              value={song.fadeSeconds}
              onChange={(fade) => onChange({ fadeSeconds: Number(fade.toFixed(1)) })}
              min={0}
              max={MAX_FADE_SECONDS}
              step={0.5}
              label={t("clips.editor.music.fade")}
            />
          </Setting>
          {short && (
            <p className="font-minecraft text-xs leading-relaxed text-white/50">{t("clips.editor.music.short")}</p>
          )}
        </>
      )}
    </section>
  );
}

export function MusicLane({
  song,
  missing,
  length,
  stretch,
  view,
  tint,
  active,
  disabled,
  onPick,
  onMute,
  t,
}: {
  song: Song;
  missing: boolean;
  length: number | null;
  stretch: MusicStretch;
  view: TimeView;
  tint: string;
  active: boolean;
  disabled: boolean;
  onPick: () => void;
  onMute: (volume: number) => void;
  t: Translate;
}) {
  const seconds = songLength(song, view, stretch, length);
  const share = (part: number) => (view.length > 0 ? (part / view.length) * 100 : 0);
  const fade = seconds > 0 ? (Math.min(song.fadeSeconds, seconds) / seconds) * 100 : 0;
  const muted = song.volume === 0;

  return (
    <Lane
      icon="solar:music-note-bold"
      name={t("clips.editor.music")}
      tint={tint}
      height="h-9"
      active={active}
      onPick={onPick}
    >
      <button
        type="button"
        aria-label={song.label || t("clips.editor.music")}
        onClick={onPick}
        className="absolute inset-y-1 overflow-hidden rounded border focus:outline-none"
        style={{
          left: `${view.percent(stretch.from)}%`,
          width: `${share(seconds)}%`,
          borderColor: missing ? "#fcd34d" : tint,
          borderStyle: missing ? "dashed" : "solid",
          backgroundColor: `${tint}${active ? "60" : "30"}`,
          opacity: muted ? 0.5 : 1,
        }}
      >
        <span
          aria-hidden="true"
          className="pointer-events-none absolute inset-y-0 right-0 bg-black/60"
          style={{ width: `${fade}%`, clipPath: "polygon(0 0, 100% 0, 100% 100%)" }}
        />
        <span className="pointer-events-none relative block truncate px-8 font-minecraft text-xs text-white">
          {song.label || t("clips.editor.music")}
        </span>
      </button>
      <ClipIconButton
        icon={muted ? "solar:volume-cross-bold" : "solar:volume-loud-bold"}
        label={t(muted ? "clips.trim.unmute" : "clips.trim.mute")}
        withTooltip={false}
        aria-pressed={muted}
        disabled={disabled}
        onClick={() => onMute(muted ? 60 : 0)}
        className="absolute left-1.5 top-1.5 z-10 h-5 w-5 border-transparent bg-transparent [&_svg]:h-3.5 [&_svg]:w-3.5"
        style={{ left: `calc(${view.percent(stretch.from)}% + 0.375rem)` }}
      />
    </Lane>
  );
}
