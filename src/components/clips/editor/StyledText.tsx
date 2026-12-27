import { useEffect, useLayoutEffect, useMemo, useRef, useState, type CSSProperties, type ReactNode } from "react";

import type { ClipTextOverlay, ClipTextStyle } from "../../../services/clip-service";
import { logWarn } from "../../../utils/logging-utils";
import { cn } from "../../../lib/utils";
import { toHex } from "./shared";
import { emojiPicture } from "./emojiPicture";
import {
  EMOJI_SIDE,
  GRADIENT,
  familyOf,
  inkSteps,
  layOutText,
  recipeOf,
  shadeOf,
  textBox,
  type FrameSize,
  type Recipe,
  type TextLine,
} from "./textLook";

const MEASURED_AT = 200;
const OVERHANG = 0.4;

let pen: CanvasRenderingContext2D | null = null;

function advanceIn(family: string): (character: string) => number {
  pen ??= document.createElement("canvas").getContext("2d");
  if (!pen) return () => 0.6;
  const context = pen;
  context.font = `${MEASURED_AT}px ${family}`;
  return (character) => context.measureText(character).width / MEASURED_AT;
}

function useFont(family: string, text: string): number {
  const [loaded, setLoaded] = useState(0);
  useEffect(() => {
    let gone = false;
    document.fonts
      .load(`${MEASURED_AT}px ${family}`, text || "A")
      .then(() => {
        if (!gone) setLoaded((count) => count + 1);
      })
      .catch((e) => logWarn(`Could not load a clip text font: ${e}`));
    return () => {
      gone = true;
    };
  }, [family, text]);
  return loaded;
}

const PLAIN: Recipe = { font: "small", fill: ["colour"], inks: [] };

function LineArt({ lines, style, colour }: { lines: TextLine[]; style: ClipTextStyle; colour: number }) {
  const recipe = recipeOf(style);
  const { plate, inks, fill } = recipe ?? PLAIN;
  const tone = (shade: (typeof fill)[number]) => toHex(shadeOf(colour, shade));
  const at = ({ left, top }: { left: number; top: number }): CSSProperties => ({
    position: "absolute",
    left: `${left}em`,
    top: `${top}em`,
  });
  const placed = lines.flatMap((line) =>
    line.parts.map(({ text, emoji, left }) => ({
      text,
      picture: emoji ? emojiPicture(text) : null,
      left: line.left + left,
      top: line.top,
    })),
  );
  const words = placed.filter(({ picture }) => picture === null);
  const inset = (1 - EMOJI_SIDE) / 2;

  return (
    <>
      {plate &&
        lines.map((line, row) =>
          line.width > 0 ? (
            <span
              key={`plate-${row}`}
              style={{
                position: "absolute",
                left: `${line.left - plate.side}em`,
                top: `${line.top - plate.above}em`,
                width: `${line.width + 2 * plate.side}em`,
                height: `${1 + 2 * plate.above}em`,
                clipPath: `inset(0 round ${plate.round}em)`,
                backgroundColor: tone(plate.colour),
              }}
            />
          ) : null,
        )}
      {inks.map((ink, index) => {
        const shadow = inkSteps(ink)
          .map(([right, down]) => `${right.toFixed(4)}em ${down.toFixed(4)}em ${2 * (ink.blur ?? 0)}em ${tone(ink.colour)}`)
          .join(", ");
        return (
          <span
            key={`ink-${index}`}
            style={{ position: "absolute", inset: 0, color: "transparent", opacity: ink.strength, textShadow: shadow }}
          >
            {words.map((part, index) => (
              <span key={index} style={at(part)}>
                {part.text}
              </span>
            ))}
          </span>
        );
      })}
      {words.map((part, index) => (
        <span
          key={`fill-${index}`}
          style={
            fill.length === 1
              ? { ...at(part), color: tone(fill[0]) }
              : {
                  ...at(part),
                  margin: `-${OVERHANG}em`,
                  padding: `${OVERHANG}em`,
                  color: "transparent",
                  backgroundImage: `linear-gradient(to bottom, ${tone(fill[0])} ${GRADIENT[0] + OVERHANG}em, ${tone(fill[1])} ${GRADIENT[1] + OVERHANG}em)`,
                  WebkitBackgroundClip: "text",
                  backgroundClip: "text",
                }
          }
        >
          {part.text}
        </span>
      ))}
      {placed.map(({ picture, left, top }, index) =>
        picture ? (
          <img
            key={`emoji-${index}`}
            src={picture}
            alt=""
            draggable={false}
            className="max-w-none"
            style={{
              ...at({ left: left + inset, top: top + inset }),
              width: `${EMOJI_SIDE}em`,
              height: `${EMOJI_SIDE}em`,
            }}
          />
        ) : null,
      )}
    </>
  );
}

const LETTERS: CSSProperties = {
  whiteSpace: "pre",
  lineHeight: 1,
  letterSpacing: "normal",
  fontWeight: "normal",
  fontKerning: "none",
  fontVariantLigatures: "none",
  textRendering: "geometricPrecision",
};

function Drawn({ height, children }: { height: number; children: ReactNode }) {
  const room = useRef<HTMLSpanElement>(null);
  const [shown, setShown] = useState(0);

  useLayoutEffect(() => {
    const element = room.current;
    if (!element) return;
    setShown(parseFloat(getComputedStyle(element).height) || 0);
    const watcher = new ResizeObserver(([entry]) => setShown(entry.contentRect.height));
    watcher.observe(element);
    return () => watcher.disconnect();
  }, []);

  return (
    <span ref={room} className="absolute inset-0 block">
      {shown > 0 && (
        <span
          className="absolute left-0 top-0 block origin-top-left"
          style={{ fontSize: MEASURED_AT, width: "1em", height: "1em", transform: `scale(${shown / (height * MEASURED_AT)})` }}
        >
          {children}
        </span>
      )}
    </span>
  );
}

export function StyledText({ overlay, frame }: { overlay: ClipTextOverlay; frame: FrameSize }) {
  const recipe = recipeOf(overlay.style);
  const family = recipe ? familyOf(recipe) : "SmallCaps, monospace";
  const loaded = useFont(family, overlay.content);
  const { content, align, vertical } = overlay;
  const { width, height } = textBox(overlay, frame);

  const lines = useMemo(
    () => layOutText(content, align, vertical, width, height, advanceIn(family)),
    [content, align, vertical, width, height, family, loaded],
  );

  return (
    <div
      aria-hidden="true"
      className={cn("pointer-events-none absolute -inset-0.5", !recipe && "overflow-hidden")}
      style={{ ...LETTERS, fontFamily: family }}
    >
      <Drawn height={height}>
        <LineArt lines={lines} style={overlay.style ?? "plain"} colour={overlay.colour} />
      </Drawn>
    </div>
  );
}

const SAMPLE = "Aa";

export function TextStyleSample({ style, colour }: { style: ClipTextStyle; colour: number }) {
  const recipe = recipeOf(style);
  const family = recipe ? familyOf(recipe) : "SmallCaps, monospace";
  const loaded = useFont(family, SAMPLE);
  const width = useMemo(() => {
    const advance = advanceIn(family);
    return [...SAMPLE].reduce((sum, character) => sum + advance(character), 0);
  }, [family, loaded]);

  return (
    <span
      aria-hidden="true"
      className="pointer-events-none relative block text-[22px]"
      style={{ ...LETTERS, fontFamily: family, width: `${width}em`, height: "1em" }}
    >
      <Drawn height={1}>
        <LineArt lines={[{ text: SAMPLE, parts: [{ text: SAMPLE, emoji: false, left: 0 }], width, left: 0, top: 0 }]} style={style} colour={colour} />
      </Drawn>
    </span>
  );
}
