import { useEffect, useRef, type RefObject } from "react";

import type { ClipFraming, ClipZoom } from "../../../services/clip-service";
import { RangeSlider } from "../../ui/RangeSlider";
import { Choice } from "./Choice";
import { guideFor, shapeRatio } from "./framing";
import type { LiveTime } from "./Playhead";
import { SHAPES, type Translate } from "./shared";
import { zoomAt } from "./zooms";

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
  zooms,
  framing,
  ratio,
  label,
}: {
  video: RefObject<HTMLVideoElement | null>;
  live: LiveTime;
  zooms: ClipZoom[];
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
      const shown = zoomAt(zooms, live.get());
      small.current ??= document.createElement("canvas");
      const tiny = small.current;
      const shrink = BLUR_LONG_SIDE / Math.max(width, height);
      tiny.width = Math.max(1, Math.round(width * shrink));
      tiny.height = Math.max(1, Math.round(height * shrink));
      tiny.getContext("2d")?.drawImage(
        element,
        (shown.left + cover.left * shown.size) * videoWidth,
        (shown.top + cover.top * shown.size) * videoHeight,
        cover.width * shown.size * videoWidth,
        cover.height * shown.size * videoHeight,
        0,
        0,
        tiny.width,
        tiny.height,
      );
      context.imageSmoothingEnabled = true;
      context.drawImage(tiny, 0, 0, width, height);
      const scale = Math.min(width / videoWidth, height / videoHeight);
      const [fitWidth, fitHeight] = [videoWidth * scale, videoHeight * scale];
      context.drawImage(
        element,
        shown.left * videoWidth,
        shown.top * videoHeight,
        shown.size * videoWidth,
        shown.size * videoHeight,
        (width - fitWidth) / 2,
        (height - fitHeight) / 2,
        fitWidth,
        fitHeight,
      );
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
  }, [framing, height, live, ratio, video, width, zooms]);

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

export function FramingPanel({
  framing,
  ratio,
  video,
  live,
  zooms,
  disabled,
  onChange,
  t,
}: {
  framing: ClipFraming;
  ratio: number;
  video: RefObject<HTMLVideoElement | null>;
  live: LiveTime;
  zooms: ClipZoom[];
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
              zooms={zooms}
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
