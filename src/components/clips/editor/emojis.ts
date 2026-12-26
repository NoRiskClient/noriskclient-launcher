import type { ClipOverlay } from "../../../services/clip-service";

export const QUICK_EMOJIS = ["🔥", "💀", "😂", "😭", "😎", "😱", "🤯", "👀", "💯", "❤️", "👑", "🏆", "🎯", "⚔️", "💎", "🎉"];

const IN_FONT = new Set("©®‼⁉™ℹ↔⏏⏭⏮⏯⏸⏹⏺Ⓜ▶◀☀☁☂☃☄☑☠☮☯☹☺♀♂♠♣♥♦⚔⚗⚠⛈⛏✂✉✔❄❣❤");

const FACE = String.raw`(?:\p{Extended_Pictographic}|\p{Emoji_Modifier})(?:\uFE0F|\p{Emoji_Modifier})?`;
const SEQUENCE = new RegExp(
  String.raw`\p{Regional_Indicator}{2}|[0-9#*]\uFE0F?\u20E3|${FACE}[\u{E0020}-\u{E007F}]*(?:\u200D${FACE})*`,
  "gu",
);

export interface Token {
  text: string;
  emoji: boolean;
}

export function tokensOf(content: string): Token[] {
  const tokens: Token[] = [];
  const letters = (text: string) => tokens.push(...[...text].map((letter) => ({ text: letter, emoji: false })));
  let from = 0;
  for (const { 0: text, index } of content.matchAll(SEQUENCE)) {
    if (IN_FONT.has(text)) continue;
    letters(content.slice(from, index));
    tokens.push({ text, emoji: true });
    from = index + text.length;
  }
  letters(content.slice(from));
  return tokens;
}

export function emojisIn(content: string): string[] {
  return [...new Set(tokensOf(content.trim()).flatMap(({ text, emoji }) => (emoji ? [text] : [])))];
}

export async function withEmojis(
  overlays: ClipOverlay[],
  store: (emoji: string) => Promise<string | null>,
): Promise<ClipOverlay[]> {
  const kept = new Map<string, string | null>();
  const result: ClipOverlay[] = [];
  for (const overlay of overlays) {
    if (overlay.kind !== "text") {
      result.push(overlay);
      continue;
    }
    const found = emojisIn(overlay.content);
    for (const text of found) {
      if (!kept.has(text)) kept.set(text, await store(text));
    }
    const emojis = found.flatMap((text) => {
      const image = kept.get(text);
      return image ? [{ text, image }] : [];
    });
    result.push(emojis.length > 0 ? { ...overlay, emojis } : overlay);
  }
  return result;
}
