import { keepClipEmoji } from "../../../services/clip-service";

const SIDE = 256;
const ROOM = SIDE * 2;
const FONT = `${SIDE * 0.75}px "Apple Color Emoji", "Segoe UI Emoji", "Noto Color Emoji", "Twemoji Mozilla", sans-serif`;
const USUAL = "😀";
const HEADER = "data:image/png;base64,";

interface Inked {
  sheet: HTMLCanvasElement;
  left: number;
  top: number;
  width: number;
  height: number;
}

const pictures = new Map<string, string | null>();
let usual = 0;

function inked(emoji: string): Inked | null {
  const sheet = document.createElement("canvas");
  sheet.width = ROOM;
  sheet.height = ROOM;
  const pen = sheet.getContext("2d", { willReadFrequently: true });
  if (!pen) return null;
  pen.font = FONT;
  pen.fillStyle = "white";
  pen.textAlign = "center";
  pen.textBaseline = "middle";
  pen.fillText([...emoji].length === 1 ? `${emoji}\uFE0F` : emoji, ROOM / 2, ROOM / 2);

  const { data } = pen.getImageData(0, 0, ROOM, ROOM);
  let [left, top, right, bottom] = [ROOM, ROOM, -1, -1];
  for (let at = 3; at < data.length; at += 4) {
    if (data[at] === 0) continue;
    const x = ((at - 3) / 4) % ROOM;
    const y = Math.floor((at - 3) / 4 / ROOM);
    left = Math.min(left, x);
    right = Math.max(right, x);
    top = Math.min(top, y);
    bottom = y;
  }
  return right < left ? null : { sheet, left, top, width: right - left + 1, height: bottom - top + 1 };
}

function drawn(emoji: string): string | null {
  const found = inked(emoji);
  if (!found) return null;
  if (usual === 0) {
    const face = inked(USUAL);
    usual = face ? Math.max(face.width, face.height) : 1;
  }
  const scale = SIDE / Math.max(usual, found.width, found.height);
  const [width, height] = [found.width * scale, found.height * scale];
  const cell = document.createElement("canvas");
  cell.width = SIDE;
  cell.height = SIDE;
  const pen = cell.getContext("2d");
  if (!pen) return null;
  pen.imageSmoothingQuality = "high";
  pen.drawImage(
    found.sheet,
    found.left,
    found.top,
    found.width,
    found.height,
    (SIDE - width) / 2,
    (SIDE - height) / 2,
    width,
    height,
  );
  return cell.toDataURL("image/png");
}

export function emojiPicture(emoji: string): string | null {
  const known = pictures.get(emoji);
  if (known !== undefined) return known;
  const picture = drawn(emoji);
  pictures.set(emoji, picture);
  return picture;
}

export async function storeEmoji(emoji: string): Promise<string | null> {
  const picture = emojiPicture(emoji);
  return picture?.startsWith(HEADER) ? keepClipEmoji(picture.slice(HEADER.length)) : null;
}
