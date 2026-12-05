import { convertFileSrc } from "@tauri-apps/api/core";
import { useAsyncResource } from "./useAsyncResource";
import { resolveImagePath } from "../services/profile-service";
import type { ImageSource } from "../types/profile";

const versions = new Map<string, number>();

export function refreshCardImage(profileId: string) {
  versions.set(profileId, Date.now());
}

export function useCardImage(source: ImageSource | null, profileId: string): string | null {
  const { data } = useAsyncResource<string | null>(
    source
      ? async () => {
          const resolved = await resolveImagePath(source, profileId);
          if (!resolved) return null;
          if (source.type === "url" || source.type === "base64") return resolved;
          const version = versions.get(profileId);
          return version ? `${convertFileSrc(resolved)}?v=${version}` : convertFileSrc(resolved);
        }
      : null,
    [JSON.stringify(source), profileId],
    null,
  );
  return data;
}
