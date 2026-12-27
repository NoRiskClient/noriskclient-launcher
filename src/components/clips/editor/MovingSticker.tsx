import { useEffect, useRef, useState, useSyncExternalStore } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";

import type { ClipMotion } from "../../../services/clip-service";
import { logError } from "../../../utils/logging-utils";
import type { LiveTime } from "./Playhead";
import { frameStart, type TimeView } from "./shared";
import { motionCell, motionFrame } from "./stickers";

export interface StickerClock {
  live: LiveTime;
  view: TimeView;
  fps: number;
  from: number;
}

const sheets = new Map<string, { users: number; loading: Promise<HTMLCanvasElement> }>();

async function loadSheet(path: string): Promise<HTMLCanvasElement> {
  const image = new Image();
  await new Promise((done, failed) => {
    image.onload = done;
    image.onerror = () => failed(new Error(`${path} could not be shown`));
    image.src = convertFileSrc(path);
  });
  const sheet = document.createElement("canvas");
  sheet.width = image.naturalWidth;
  sheet.height = image.naturalHeight;
  sheet.getContext("2d")?.drawImage(image, 0, 0);
  return sheet;
}

export function useSheet(path: string | null | undefined): { sheet: HTMLCanvasElement | null; broken: boolean } {
  const [state, setState] = useState<{ sheet: HTMLCanvasElement | null; broken: boolean }>({ sheet: null, broken: false });

  useEffect(() => {
    if (!path) return;
    let alive = true;
    const shared = sheets.get(path) ?? { users: 0, loading: loadSheet(path) };
    shared.users += 1;
    sheets.set(path, shared);
    shared.loading.then(
      (sheet) => {
        if (alive) setState({ sheet, broken: false });
      },
      (e) => {
        logError(`Could not show a moving sticker: ${e}`);
        if (alive) setState({ sheet: null, broken: true });
      },
    );
    return () => {
      alive = false;
      setState({ sheet: null, broken: false });
      shared.users -= 1;
      if (shared.users === 0) sheets.delete(path);
    };
  }, [path]);

  return state;
}

export function MovingSticker({
  sheet,
  motion,
  clock,
  from,
}: {
  sheet: HTMLCanvasElement;
  motion: ClipMotion;
  clock: StickerClock;
  from: number;
}) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const { live, view, fps } = clock;
  const begun = view.toView(Math.max(from, clock.from));
  const frame = useSyncExternalStore(live.subscribe, () =>
    motionFrame(motion, view.toView(frameStart(live.get(), fps)) - begun),
  );

  useEffect(() => {
    const context = canvas.current?.getContext("2d");
    if (!context) return;
    const [left, top] = motionCell(motion, frame);
    context.clearRect(0, 0, motion.width, motion.height);
    context.drawImage(sheet, left, top, motion.width, motion.height, 0, 0, motion.width, motion.height);
  }, [frame, motion, sheet]);

  return (
    <canvas
      ref={canvas}
      width={motion.width}
      height={motion.height}
      className="pointer-events-none absolute -inset-0.5 h-[calc(100%+4px)] w-[calc(100%+4px)] max-w-none object-contain"
    />
  );
}
