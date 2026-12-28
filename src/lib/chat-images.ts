export const CHAT_IMAGE_TYPES = ["image/png", "image/jpeg", "image/webp"];
export const MAX_CHAT_IMAGES = 4;

export interface ImageUpload {
  name: string;
  data: string;
}

export function acceptImages<T extends { type: string }>(current: T[], incoming: T[]): T[] {
  const images = incoming.filter((file) => CHAT_IMAGE_TYPES.includes(file.type));
  return [...current, ...images].slice(0, MAX_CHAT_IMAGES);
}

export function imageBox(width: number, height: number, max: number): { width: number; height: number } {
  if (width <= 0 || height <= 0) return { width: max, height: max };
  const scale = Math.min(1, max / Math.max(width, height));
  return { width: Math.round(width * scale), height: Math.round(height * scale) };
}

export function bytesToBase64(bytes: Uint8Array): string {
  let binary = "";
  const chunk = 0x8000;
  for (let i = 0; i < bytes.length; i += chunk) {
    binary += String.fromCharCode(...bytes.subarray(i, i + chunk));
  }
  return btoa(binary);
}

export async function toUpload(file: File): Promise<ImageUpload> {
  return { name: file.name || "image", data: bytesToBase64(new Uint8Array(await file.arrayBuffer())) };
}
