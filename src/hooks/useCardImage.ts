import { convertFileSrc } from "@tauri-apps/api/core";
import { useAsyncResource } from "./useAsyncResource";
import { resolveImagePath } from "../services/profile-service";
import type { ImageSource } from "../types/profile";

export function useCardImage(source: ImageSource | null, profileId: string): string | null {
  const { data } = useAsyncResource<string | null>(
    source
      ? async () => {
          const resolved = await resolveImagePath(source, profileId);
          if (!resolved) return null;
          return source.type === "url" || source.type === "base64" ? resolved : `${convertFileSrc(resolved)}?v=${Date.now()}`;
        }
      : null,
    [JSON.stringify(source), profileId],
    null,
  );
  return data;
}
