import { useCallback, useRef, useState } from "react";
import { toast } from "react-hot-toast";

import {
  cancelExport,
  exportGif,
  exportVertical,
  samePath,
  type ClipEffect,
  type ClipFraming,
  type ClipOverlay,
  type ClipRemoved,
  type ClipRender,
  type ClipSpeed,
  type ClipZoom,
  type Span,
  type TrackCut,
  type TrackLevel,
} from "../../services/clip-service";
import { logError } from "../../utils/logging-utils";
import { canCopy, madeClip, madeGif, outputLimits, type ClipOutput, type MadeClip } from "./editor/output";
import { storeEmoji } from "./editor/emojiPicture";
import { withEmojis } from "./editor/emojis";
import type { Song } from "./editor/music";
import type { ClipFades } from "./editor/fades";
import type { Translate } from "./editor/shared";
import { clipFailure, useClipEngineEvents, writeFailed } from "./useClipEngineEvents";

interface RenderProgress {
  done: number;
  total: number;
}

export interface ClipEdit extends ClipFraming {
  overlays: ClipOverlay[];
  start: number;
  end: number;
  levels: TrackLevel[];
  videoStart: number | null;
  videoEnd: number | null;
  removed: ClipRemoved[];
  blanked: Span[];
  hushed: TrackCut[];
  zooms: ClipZoom[];
  speeds: ClipSpeed[];
  effects: ClipEffect[];
  fades: ClipFades;
  keepTracks: boolean;
  output: ClipOutput;
  song: Song | null;
}

interface Job {
  kind: "trim" | "export" | "gif";
  destination: string | null;
  cancelled: boolean;
}

const FAILURES: Record<string, string> = {
  clip_too_large: "clips.editor.export.did_not_fit",
  media_unreadable: "clips.editor.media.unusable",
};

interface Options {
  path: string;
  onDone: (made: MadeClip) => void;
  onTrim: (
    startSeconds: number,
    endSeconds: number,
    levels: TrackLevel[],
    videoStartSeconds: number | null,
    videoEndSeconds: number | null,
  ) => Promise<string | null>;
  t: Translate;
}

function renderOf(edit: ClipEdit): ClipRender {
  return {
    shape: edit.shape,
    focusX: edit.focusX,
    focusY: edit.focusY,
    backdrop: edit.backdrop,
    overlays: edit.overlays,
    startSeconds: edit.start,
    endSeconds: edit.end,
    levels: edit.levels,
    videoStartSeconds: edit.videoStart,
    videoEndSeconds: edit.videoEnd,
    removed: edit.removed.map(({ startSeconds, endSeconds }) => ({ startSeconds, endSeconds })),
    blanked: edit.blanked,
    muted: edit.hushed,
    music: edit.song && {
      file: edit.song.file,
      fromSeconds: edit.song.fromSeconds,
      volume: edit.song.volume,
      fadeSeconds: edit.song.fadeSeconds,
    },
    zooms: edit.zooms,
    speeds: edit.speeds,
    transitions: edit.removed.flatMap(({ startSeconds, transition }) =>
      transition ? [{ ...transition, atSeconds: startSeconds }] : [],
    ),
    effects: edit.effects,
    fadeInSeconds: edit.fades.fadeIn,
    fadeOutSeconds: edit.fades.fadeOut,
    keepTracks: edit.keepTracks,
    ...outputLimits(edit.output),
  };
}

export function useClipRender({ path, onDone, onTrim, t }: Options) {
  const [rendering, setRendering] = useState<RenderProgress | null>(null);
  const [cancelling, setCancelling] = useState(false);
  const job = useRef<Job | null>(null);

  const finish = useCallback(() => {
    job.current = null;
    setRendering(null);
    setCancelling(false);
  }, []);

  const mine = (source: string, destination: string | null | undefined, kind?: Job["kind"]) => {
    const current = job.current;
    if (!current || (kind && current.kind !== kind)) return false;
    if (current.destination && destination) return samePath(current.destination, destination);
    return samePath(source, path);
  };

  const succeed = (made: MadeClip, message: string) => {
    finish();
    toast.success(message);
    onDone(made);
  };

  const fail = (message: string) => {
    finish();
    toast.error(message);
  };

  useClipEngineEvents({
    clip_export_progress: (progress) => {
      if (job.current?.kind === "trim" || !mine(progress.source, progress.destination)) return;
      setRendering({ done: progress.done, total: progress.total });
    },
    clip_exported: (clip) => {
      if (mine(clip.source, clip.path, "export")) succeed(madeClip(clip), t("clips.trim.saved"));
    },
    clip_trimmed: (clip) => {
      if (mine(clip.source, clip.path, "trim")) succeed(madeClip(clip), t("clips.trim.saved"));
    },
    clip_gif_exported: (gif) => {
      if (!mine(gif.source, gif.path, "gif")) return;
      succeed(madeGif(gif), gif.truncated ? t("clips.gallery.gif_done_shortened") : t("clips.gallery.gif_done"));
    },
    clip_export_cancelled: (cancelled) => {
      if (!mine(cancelled.source, cancelled.destination)) return;
      finish();
      toast(t("clips.editor.export.cancelled"));
    },
    clip_engine_stopped: () => {
      if (job.current) fail(t("clips.trim.failed"));
    },
    clip_error: (error) => {
      if (!job.current || !writeFailed(error, path)) return;
      if (error.destination && !mine(path, error.destination)) return;
      fail(t(FAILURES[error.code] ?? "clips.trim.failed"));
    },
  });

  const stop = useCallback(
    (destination: string) => {
      cancelExport(destination).catch((e) => {
        logError(`Could not cancel the export: ${e}`);
        setCancelling(false);
        toast.error(clipFailure(e, t));
      });
    },
    [t],
  );

  const cancel = useCallback(() => {
    const current = job.current;
    if (!current || current.cancelled) return;
    current.cancelled = true;
    setCancelling(true);
    if (current.destination) stop(current.destination);
  }, [stop]);

  const save = useCallback(
    async (edit: ClipEdit) => {
      const kind = canCopy(edit) ? "trim" : edit.output.format === "gif" ? "gif" : "export";
      const current: Job = { kind, destination: null, cancelled: false };
      job.current = current;
      setRendering({ done: 0, total: 0 });
      try {
        const destination =
          kind === "trim"
            ? await onTrim(edit.start, edit.end, edit.levels, edit.videoStart, edit.videoEnd)
            : await (kind === "gif" ? exportGif : exportVertical)(
                path,
                renderOf({ ...edit, overlays: await withEmojis(edit.overlays, storeEmoji) }),
              );
        if (job.current !== current) return;
        if (destination === null) {
          finish();
          return;
        }
        current.destination = destination;
        if (current.cancelled) stop(destination);
      } catch (e) {
        logError(`Could not render the clip: ${e}`);
        if (job.current !== current) return;
        finish();
        toast.error(clipFailure(e, t));
      }
    },
    [finish, onTrim, path, stop, t],
  );

  const percent =
    rendering && rendering.total > 0 ? Math.round((rendering.done / rendering.total) * 100) : null;

  return { rendering: rendering !== null, percent, save, cancel, cancelling };
}
