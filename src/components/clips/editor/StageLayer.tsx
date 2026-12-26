import { useLayoutEffect, useMemo, useRef, type ReactNode, type RefObject } from "react";

import type { ClipOverlay, Span } from "../../../services/clip-service";
import { joinCover, meetingAt } from "./joins";
import {
  GRAIN_CELL,
  GRAIN_SIDE,
  TINTS,
  ageAt,
  grainAt,
  shownPart,
  strongest,
  tearAt,
  toneAt,
  vignette,
  type Tear,
} from "./looks";
import { atReference, blurSigma, REFERENCE_HEIGHT } from "./overlayGeometry";
import type { LiveTime } from "./Playhead";
import { toHex } from "./shared";
import { shownBy, type Pair, type Role, type Scene } from "./stage";
import { zoomTransform } from "./zooms";

const TEAR_WIDTH = 640;
const LATE_FRAME_MS = 140;
const CHANNELS = ["#f00", "#0f0", "#00f"];

let grainTile: string | null = null;

function grainImage(): string {
  if (grainTile !== null) return grainTile;
  const canvas = document.createElement("canvas");
  canvas.width = canvas.height = GRAIN_SIDE;
  const context = canvas.getContext("2d");
  if (!context) return "";
  const image = context.createImageData(GRAIN_SIDE, GRAIN_SIDE);
  for (let cell = 0; cell < GRAIN_SIDE * GRAIN_SIDE; cell++) {
    const speck = grainAt(cell);
    image.data.fill(speck > 0 ? 255 : 0, cell * 4, cell * 4 + 3);
    image.data[cell * 4 + 3] = Math.round((Math.abs(speck) * 255) / 127);
  }
  context.putImageData(image, 0, 0);
  grainTile = `url(${canvas.toDataURL()})`;
  return grainTile;
}

function covers(span: Span, seconds: number): boolean {
  return seconds >= span.startSeconds && seconds < span.endSeconds;
}

interface Bench {
  picture: HTMLCanvasElement;
  part: HTMLCanvasElement;
  tiny: HTMLCanvasElement;
}

function newBench(): Bench {
  const canvas = () => document.createElement("canvas");
  return { picture: canvas(), part: canvas(), tiny: canvas() };
}

function hide(context: CanvasRenderingContext2D, bench: Bench, overlay: ClipOverlay) {
  const { width, height } = context.canvas;
  const [left, top] = [overlay.left * width, overlay.top * height];
  const [across, down] = [overlay.width * width, overlay.height * height];
  if (overlay.kind === "box") {
    context.fillStyle = toHex(overlay.colour);
    context.fillRect(left, top, across, down);
  }
  if (overlay.kind !== "blur" || across < 1 || down < 1) return;
  const coarse = Math.max(1, (blurSigma(overlay.strength) * height) / REFERENCE_HEIGHT);
  const { tiny } = bench;
  tiny.width = Math.max(1, Math.round(across / coarse));
  tiny.height = Math.max(1, Math.round(down / coarse));
  tiny.getContext("2d")?.drawImage(context.canvas, left, top, across, down, 0, 0, tiny.width, tiny.height);
  context.drawImage(tiny, left, top, across, down);
}

function drawTear(
  canvas: HTMLCanvasElement,
  video: HTMLVideoElement,
  bench: Bench,
  tear: Tear,
  blank: boolean,
  hiding: ClipOverlay[],
) {
  if (video.videoWidth === 0 || video.videoHeight === 0) return;
  const width = TEAR_WIDTH;
  const height = Math.max(1, Math.round((width * video.videoHeight) / video.videoWidth));
  for (const sheet of [canvas, bench.picture, bench.part]) {
    if (sheet.width !== width) sheet.width = width;
    if (sheet.height !== height) sheet.height = height;
  }
  const [out, picture, part] = [canvas, bench.picture, bench.part].map((sheet) => sheet.getContext("2d"));
  if (!out || !picture || !part) return;

  picture.fillStyle = "#000";
  if (blank) picture.fillRect(0, 0, width, height);
  else picture.drawImage(video, 0, 0, width, height);
  for (const overlay of hiding) hide(picture, bench, overlay);
  for (const { top, height: tall, shift } of tear.bands) {
    const [from, rows, by] = [Math.round(top * height), Math.max(1, Math.round(tall * height)), shift * width];
    part.globalCompositeOperation = "source-over";
    part.drawImage(bench.picture, 0, 0);
    for (const turn of [-width, 0, width]) {
      picture.drawImage(bench.part, 0, from, width, rows, by + turn, from, width, rows);
    }
  }

  out.globalCompositeOperation = "source-over";
  out.fillStyle = "#000";
  out.fillRect(0, 0, width, height);
  out.globalCompositeOperation = "lighter";
  for (const [index, channel] of CHANNELS.entries()) {
    const by = tear.split * width * (1 - index);
    part.globalCompositeOperation = "source-over";
    for (const turn of [-width, 0, width]) part.drawImage(bench.picture, by + turn, 0);
    part.globalCompositeOperation = "multiply";
    part.fillStyle = channel;
    part.fillRect(0, 0, width, height);
    out.drawImage(bench.part, 0, 0);
  }
}

function shade(element: HTMLElement | null, opacity: number) {
  if (!element) return;
  element.style.display = opacity > 0 ? "" : "none";
  element.style.opacity = opacity > 0 ? String(opacity) : "";
}

export function StageLayer({
  role,
  live,
  scene,
  pair,
  whole,
  video,
  blanked,
  overlays,
  children,
  art,
}: {
  role: Role;
  live: LiveTime;
  scene: Scene;
  pair: RefObject<Pair>;
  whole: boolean;
  video: RefObject<HTMLVideoElement | null>;
  blanked: Span[];
  overlays: ClipOverlay[];
  children: ReactNode;
  art?: ReactNode;
}) {
  const sheet = useRef<HTMLDivElement>(null);
  const layer = useRef<HTMLDivElement>(null);
  const picture = useRef<HTMLDivElement>(null);
  const blank = useRef<HTMLDivElement>(null);
  const tints = useRef<HTMLDivElement>(null);
  const grain = useRef<HTMLDivElement>(null);
  const scratch = useRef<HTMLDivElement>(null);
  const edges = useRef<HTMLDivElement>(null);
  const flash = useRef<HTMLDivElement>(null);
  const torn = useRef<HTMLCanvasElement>(null);
  const bench = useMemo(newBench, []);
  const { effects, visible } = scene;
  const hiding = useMemo(() => overlays.filter(({ kind }) => kind === "blur" || kind === "box"), [overlays]);

  useLayoutEffect(() => {
    let late = 0;

    const tear = (seconds: number) => {
      const canvas = torn.current;
      if (!canvas) return;
      const now = tearAt(effects, seconds);
      canvas.style.display = now ? "" : "none";
      if (!now || !video.current || (role === "spare" && pair.current?.spare === "off")) return;
      const hidden = hiding.filter((overlay) => covers(overlay, seconds));
      drawTear(canvas, video.current, bench, now, blanked.some((span) => covers(span, seconds)), hidden);
    };

    const show = () => {
      if (!pair.current || !sheet.current || !layer.current || !picture.current) return;
      const shown = shownBy(scene, role, pair.current, live.get());
      const { seconds, inset, shift, opacity } = shown;
      sheet.current.style.opacity = opacity < 1 ? String(opacity) : "";
      sheet.current.style.transform = shift !== 0 ? `translateX(${shift * 100}%)` : "";
      sheet.current.style.clipPath =
        inset[0] > 0 || inset[1] > 0 ? `inset(0 ${inset[0] * 100}% 0 ${inset[1] * 100}%)` : "";
      layer.current.style.transform = whole ? "" : zoomTransform(shown.picture);
      shade(blank.current, blanked.some((span) => covers(span, seconds)) ? 1 : 0);
      if (effects.length === 0) {
        picture.current.style.filter = "";
        return;
      }

      const tone = toneAt(effects, seconds);
      picture.current.style.filter = tone.filter;
      tone.tints.forEach((share, index) => shade((tints.current?.children[index] as HTMLElement) ?? null, share));
      const age = ageAt(effects, seconds);
      shade(grain.current, age?.grain ?? 0);
      shade(scratch.current, age?.scratch == null ? 0 : age.scratched);
      if (grain.current && age) {
        const by = (cells: number) => `calc(-${cells * GRAIN_CELL} * ${atReference(1)})`;
        grain.current.style.backgroundPosition = `${by(age.across)} ${by(age.down)}`;
      }
      if (scratch.current && age?.scratch != null) scratch.current.style.left = `${age.scratch * 100}%`;
      const peak = strongest(effects, "vignette", seconds);
      shade(edges.current, peak > 0 ? 1 : 0);
      if (edges.current && peak > 0) {
        const part = shownPart(whole ? { left: 0, top: 0, size: 1 } : shown.picture, visible);
        for (const side of ["left", "top", "width", "height"] as const) {
          edges.current.style[side] = `${part[side] * 100}%`;
        }
        edges.current.style.backgroundImage = vignette(peak);
      }
      shade(flash.current, strongest(effects, "flash", seconds));
      tear(seconds);
      window.clearTimeout(late);
      if (torn.current && video.current?.paused) late = window.setTimeout(() => tear(seconds), LATE_FRAME_MS);
    };

    show();
    const stop = live.subscribe(show);
    return () => {
      stop();
      window.clearTimeout(late);
    };
  }, [bench, blanked, effects, hiding, live, pair, role, scene, video, visible, whole]);

  return (
    <div ref={sheet} data-stage={role} className={role === "spare" ? "pointer-events-none absolute inset-0" : "absolute inset-0"}>
      <div ref={layer} data-zoom-layer="" className="absolute inset-0 origin-top-left">
        <div ref={picture} className="absolute inset-0">
          {children}
          <div ref={blank} className="pointer-events-none absolute inset-0 bg-black" style={{ display: "none" }} />
          {effects.some(({ kind }) => kind === "glitch") && (
            <canvas ref={torn} aria-hidden="true" className="pointer-events-none absolute inset-0 h-full w-full" />
          )}
        </div>
        {effects.length > 0 && (
          <div className="pointer-events-none absolute inset-0 overflow-hidden">
            <div ref={tints}>
              {TINTS.map((colour) => (
                <div key={colour} className="absolute inset-0" style={{ backgroundColor: colour }} />
              ))}
            </div>
            {effects.some(({ kind }) => kind === "film") && (
              <>
                <div
                  ref={grain}
                  className="absolute inset-0"
                  style={{
                    backgroundImage: grainImage(),
                    backgroundSize: `${atReference(GRAIN_SIDE * GRAIN_CELL)} ${atReference(GRAIN_SIDE * GRAIN_CELL)}`,
                    imageRendering: "pixelated",
                  }}
                />
                <div ref={scratch} className="absolute inset-y-0 bg-white" style={{ width: atReference(2) }} />
              </>
            )}
            <div ref={edges} className="absolute" />
            <div ref={flash} className="absolute inset-0 bg-white" />
          </div>
        )}
        {art && (
          <div aria-hidden="true" className="pointer-events-none absolute inset-0 [&_*]:pointer-events-none">
            {art}
          </div>
        )}
      </div>
    </div>
  );
}

export function JoinCover({ live, scene }: { live: LiveTime; scene: Scene }) {
  const cover = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const show = () => {
      const shown = joinCover(meetingAt(scene.joins, scene.view, live.get()));
      shade(cover.current, shown?.opacity ?? 0);
      if (cover.current && shown) cover.current.style.backgroundColor = shown.colour;
    };
    show();
    return live.subscribe(show);
  }, [live, scene]);
  return <div ref={cover} data-join-cover="" className="pointer-events-none absolute inset-0" style={{ display: "none" }} />;
}
