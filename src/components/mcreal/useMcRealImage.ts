import { useEffect, useState } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import { getMcRealPostImage } from "../../services/mcreal-service";
import type { McRealImageSlot } from "../../types/mcreal";

interface McRealImageState {
  url: string | null;
  blurred: boolean;
  failed: boolean;
}

export function useMcRealImage(postId: string, slot: McRealImageSlot, unlocked: boolean): McRealImageState {
  const [state, setState] = useState<McRealImageState>({ url: null, blurred: false, failed: false });

  useEffect(() => {
    let cancelled = false;
    getMcRealPostImage(postId, slot)
      .then((file) => {
        if (!cancelled) setState({ url: convertFileSrc(file.path), blurred: file.blurred, failed: false });
      })
      .catch(() => {
        if (!cancelled) setState((previous) => ({ ...previous, failed: true }));
      });
    return () => {
      cancelled = true;
    };
  }, [postId, slot, unlocked]);

  return state;
}
