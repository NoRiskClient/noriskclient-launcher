import { useEffect, useMemo, useState, type CSSProperties } from "react";

import type { ClipTextOverlay, ClipTextStyle } from "../../../services/clip-service";
import { logWarn } from "../../../utils/logging-utils";
import { REFERENCE_HEIGHT, atReference } from "./overlayGeometry";
import { toHex } from "./shared";
import { GRADIENT, familyOf, inkSteps, layOutText, recipeOf, shadeOf, type TextLine } from "./textLook";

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

function LineArt({ lines, style, colour }: { lines: TextLine[]; style: ClipTextStyle; colour: number }) {
  const recipe = recipeOf(style);
  if (!recipe) return null;

  const { plate, inks, fill } = recipe;
  const tone = (shade: (typeof fill)[number]) => toHex(shadeOf(colour, shade));
  const at = (line: TextLine): CSSProperties => ({
    position: "absolute",
    left: `${line.left}em`,
    top: `${line.top}em`,
  });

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
            {lines.map((line, row) => (
              <span key={row} style={at(line)}>
                {line.text}
              </span>
            ))}
          </span>
        );
      })}
      {lines.map((line, row) => (
        <span
          key={`fill-${row}`}
          style={
            fill.length === 1
              ? { ...at(line), color: tone(fill[0]) }
              : {
                  ...at(line),
                  margin: `-${OVERHANG}em`,
                  padding: `${OVERHANG}em`,
                  color: "transparent",
                  backgroundImage: `linear-gradient(to bottom, ${tone(fill[0])} ${GRADIENT[0] + OVERHANG}em, ${tone(fill[1])} ${GRADIENT[1] + OVERHANG}em)`,
                  WebkitBackgroundClip: "text",
                  backgroundClip: "text",
                }
          }
        >
          {line.text}
        </span>
      ))}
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

export function StyledText({ overlay, ratio }: { overlay: ClipTextOverlay; ratio: number }) {
  const recipe = recipeOf(overlay.style);
  const family = recipe ? familyOf(recipe) : "SmallCaps, monospace";
  const loaded = useFont(family, overlay.content);
  const { content, align, vertical, size } = overlay;
  const width = (overlay.width * REFERENCE_HEIGHT * ratio) / size;
  const height = (overlay.height * REFERENCE_HEIGHT) / size;

  const lines = useMemo(
    () => layOutText(content, align, vertical, width, height, advanceIn(family)),
    [content, align, vertical, width, height, family, loaded],
  );

  return (
    <div
      aria-hidden="true"
      className="pointer-events-none absolute -inset-0.5"
      style={{ ...LETTERS, fontFamily: family, fontSize: atReference(size) }}
    >
      <LineArt lines={lines} style={overlay.style ?? "plain"} colour={overlay.colour} />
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
      {recipe ? (
        <LineArt lines={[{ text: SAMPLE, width, left: 0, top: 0 }]} style={style} colour={colour} />
      ) : (
        <span style={{ color: toHex(colour) }}>{SAMPLE}</span>
      )}
    </span>
  );
}
