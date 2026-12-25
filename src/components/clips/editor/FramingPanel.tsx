import { useEffect, useRef, type RefObject } from "react";

import type { ClipFraming } from "../../../services/clip-service";
import { cn } from "../../../lib/utils";
import { RangeSlider } from "../../ui/RangeSlider";
import { guideFor, shapeRatio } from "./framing";
import type { LiveTime } from "./Playhead";
import { SHAPES, type Translate } from "./shared";

const PREVIEW_LONG_SIDE = 150;
const BLUR_LONG_SIDE = 16;
const LATE_FRAME_MS = 140;

const FILLS = [
  { backdrop: false, label: "clips.editor.shape.crop" },
  { backdrop: true, label: "clips.editor.shape.backdrop" },
];

function BackdropPreview({
  video,
  live,
  framing,
  ratio,
  label,
}: {
  video: RefObject<HTMLVideoElement | null>;
  live: LiveTime;
  framing: ClipFraming;
  ratio: number;
  label: string;
}) {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const small = useRef<HTMLCanvasElement | null>(null);
  const target = shapeRatio(framing.shape) ?? ratio;
  const width = Math.round(target >= 1 ? PREVIEW_LONG_SIDE : PREVIEW_LONG_SIDE * target);
  const height = Math.round(target >= 1 ? PREVIEW_LONG_SIDE / target : PREVIEW_LONG_SIDE);

  useEffect(() => {
    let frame = 0;
    let late = 0;

    const draw = () => {
      const element = video.current;
      const context = canvasRef.current?.getContext("2d");
      if (!element || !context || element.videoWidth === 0) return;
      const { videoWidth, videoHeight } = element;
      const cover = guideFor({ ...framing, focusX: 0.5, focusY: 0.5 }, ratio);
      if (!cover) return;
      small.current ??= document.createElement("canvas");
      const tiny = small.current;
      const shrink = BLUR_LONG_SIDE / Math.max(width, height);
      tiny.width = Math.max(1, Math.round(width * shrink));
      tiny.height = Math.max(1, Math.round(height * shrink));
      tiny.getContext("2d")?.drawImage(
        element,
        cover.left * videoWidth,
        cover.top * videoHeight,
        cover.width * videoWidth,
        cover.height * videoHeight,
        0,
        0,
        tiny.width,
        tiny.height,
      );
      context.imageSmoothingEnabled = true;
      context.drawImage(tiny, 0, 0, width, height);
      const scale = Math.min(width / videoWidth, height / videoHeight);
      const [fitWidth, fitHeight] = [videoWidth * scale, videoHeight * scale];
      context.drawImage(element, (width - fitWidth) / 2, (height - fitHeight) / 2, fitWidth, fitHeight);
    };

    const plan = () => {
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(draw);
      window.clearTimeout(late);
      late = window.setTimeout(draw, LATE_FRAME_MS);
    };

    plan();
    const stop = live.subscribe(plan);
    return () => {
      stop();
      cancelAnimationFrame(frame);
      window.clearTimeout(late);
    };
  }, [framing, height, live, ratio, video, width]);

  return (
    <div className="flex flex-col gap-2">
      <span className="font-minecraft text-xs uppercase tracking-wider text-white/50">{label}</span>
      <canvas
        ref={canvasRef}
        width={width}
        height={height}
        role="img"
        aria-label={label}
        className="self-center rounded border border-white/10 bg-black"
      />
    </div>
  );
}

function Choice({
  on,
  disabled,
  onPick,
  children,
}: {
  on: boolean;
  disabled: boolean;
  onPick: () => void;
  children: string;
}) {
  return (
    <button
      type="button"
      onClick={onPick}
      disabled={disabled}
      aria-pressed={on}
      className={cn(
        "rounded border px-2 py-2.5 font-minecraft text-xs leading-tight transition-colors",
        on ? "border-white/20 bg-white/10 text-white" : "border-white/10 bg-black/30 text-white/60",
        disabled
          ? "cursor-not-allowed opacity-40"
          : !on && "hover:border-white/20 hover:bg-white/5 hover:text-white",
      )}
    >
      {children}
    </button>
  );
}

export function FramingPanel({
  framing,
  ratio,
  video,
  live,
  disabled,
  onChange,
  t,
}: {
  framing: ClipFraming;
  ratio: number;
  video: RefObject<HTMLVideoElement | null>;
  live: LiveTime;
  disabled: boolean;
  onChange: (patch: Partial<ClipFraming>) => void;
  t: Translate;
}) {
  const guide = guideFor(framing, ratio);
  const across = guide !== null && guide.width < 1;
  const movable = guide !== null && !framing.backdrop && (across || guide.height < 1);

  return (
    <>
      <div className="grid grid-cols-2 gap-2">
        {SHAPES.map((entry) => (
          <Choice
            key={entry.choice}
            on={framing.shape === entry.choice}
            disabled={disabled}
            onPick={() => onChange({ shape: entry.choice })}
          >
            {t(entry.label)}
          </Choice>
        ))}
      </div>

      {guide && (
        <>
          <div className="grid grid-cols-2 gap-2">
            {FILLS.map((fill) => (
              <Choice
                key={fill.label}
                on={framing.backdrop === fill.backdrop}
                disabled={disabled}
                onPick={() => onChange({ backdrop: fill.backdrop })}
              >
                {t(fill.label)}
              </Choice>
            ))}
          </div>

          {movable && (
            <div className="flex flex-col gap-2">
              <span className="font-minecraft text-xs uppercase tracking-wider text-white/50">
                {t("clips.editor.shape.position")}
              </span>
              <RangeSlider
                value={Math.round((across ? framing.focusX : framing.focusY) * 100)}
                onChange={(value) => onChange(across ? { focusX: value / 100 } : { focusY: value / 100 })}
                min={0}
                max={100}
                step={1}
                size="sm"
                showValue={false}
                disabled={disabled}
                label={t("clips.editor.shape.position")}
              />
            </div>
          )}

          {framing.backdrop && (
            <BackdropPreview
              video={video}
              live={live}
              framing={framing}
              ratio={ratio}
              label={t("clips.editor.shape.result")}
            />
          )}
        </>
      )}
    </>
  );
}
