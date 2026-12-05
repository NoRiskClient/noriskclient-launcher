import { convertFileSrc } from "@tauri-apps/api/core";
import { useAsyncResource } from "./useAsyncResource";
import { getImageThumbnail, listProfileScreenshots } from "../services/tauri-service";
import { timeOf } from "../utils/profile-sort";

const THUMBNAIL_SIZE = 512;

export function useLatestScreenshot(profileId: string | null): string | null {
  const { data } = useAsyncResource<string | null>(
    profileId
      ? async () => {
          const shots = await listProfileScreenshots(profileId);
          const latest = shots.reduce<(typeof shots)[number] | null>(
            (best, shot) => (!best || timeOf(shot.modified) > timeOf(best.modified) ? shot : best),
            null,
          );
          return latest ? convertFileSrc(await getImageThumbnail(latest.path, THUMBNAIL_SIZE)) : null;
        }
      : null,
    [profileId],
    null,
  );
  return data;
}
