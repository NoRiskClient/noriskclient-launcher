import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, useSyncExternalStore } from "react";
import { Icon } from "@iconify/react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { toast } from "react-hot-toast";
import { Group, Panel as LayoutPanel, useDefaultLayout, usePanelRef } from "react-resizable-panels";

import { Button } from "../ui/buttons/Button";
import { WindowFrame } from "../ui/WindowFrame";
import { useThemeStore } from "../../store/useThemeStore";
import {
  type ClipDetails,
  type ClipMediaFile,
  type ClipOverlay,
  type ClipEffect,
  type ClipFraming,
  type ClipTransition,
  type ClipSpeed,
  type ClipZoom,
  type Span,
  type TrackLevel,
  addClipSticker,
  revealClip,
} from "../../services/clip-service";
import { TrackLevelControl, trackName } from "./ClipTimeline";
import { ClipIconButton } from "./ClipIconButton";
import { cn } from "../../lib/utils";
import { useTrimPreview } from "./useTrimPreview";
import { useClipMedia } from "./useClipMedia";
import { useMusicPreview } from "./useMusicPreview";
import { usePlayback } from "./usePlayback";
import { typing, useEditHistory } from "./useEditHistory";
import { parseErrorMessage } from "../../utils/error-utils";
import { useGlobalModalStore } from "../../hooks/useGlobalModal";
import { useClipRender } from "./useClipRender";
import { useClipDraft } from "./useClipDraft";
import { NoticeBar } from "./editor/NoticeBar";
import { ResultBar } from "./editor/ResultBar";
import {
  MIN_LENGTH,
  SNAP_PIXELS,
  TOOLS,
  OVERLAY_NAME,
  type Panel,
  PANELS,
  type LaneWindow,
  NO_WINDOW,
  type Translate,
  clamp,
  tidy,
  laneWindow,
  formatTime,
  timeView,
  afterFrame,
  beforeFrame,
  edgesOf,
  frameRate,
  snapOffset,
  stepFrame,
} from "./editor/shared";
import { useFilmstrip } from "./editor/useFilmstrip";
import { holdPointer, useWindowDrag } from "./editor/useWindowDrag";
import { useTimelineZoom } from "./editor/useTimelineZoom";
import { PlayheadClock, PlayheadMark, usePlayhead } from "./editor/Playhead";
import { silenced, useCuts, type MarkEdge, type PartLane } from "./editor/useCuts";
import { useOverlays } from "./editor/useOverlays";
import { useTransportKeys } from "./editor/useTransportKeys";
import { FramingPanel } from "./editor/FramingPanel";
import { DEFAULT_FRAMING, guideFor, movedFocus, type Guide } from "./editor/framing";
import { EffectsPanel } from "./editor/EffectsPanel";
import { FadeCover, FadeMarks } from "./editor/FadePreview";
import {
  JOIN_ICON,
  JoinInspector,
  LookInspector,
  SPEED_ICON,
  SpeedInspector,
  ZOOM_ICON,
  ZoomInspector,
} from "./editor/EffectInspector";
import { NEW_TRANSITION, TRANSITIONS, findJoins, longestTransition, meetingAt, needsBoth, spreadTransition } from "./editor/joins";
import { EASE_SECONDS, EFFECTS, clearestMoment, effectInfo } from "./editor/looks";
import { JoinCover, StageLayer } from "./editor/StageLayer";
import { shownBy, type Pair, type Scene } from "./editor/stage";
import { ZoomGuide, ZoomLayer } from "./editor/ZoomPreview";
import { NEW_ZOOM } from "./editor/zooms";
import { NEW_SPEED, draggedBy, rateAt } from "./editor/speeds";
import { useStretches } from "./editor/useStretches";
import { NO_FADES, fadeLevel, fadeSteps, type ClipFades } from "./editor/fades";
import { OutputPanel } from "./editor/OutputPanel";
import { DEFAULT_OUTPUT, keepsTracks, type ClipOutput, type MadeClip } from "./editor/output";
import { MusicLane, MusicPanel } from "./editor/MusicPanel";
import { newSong, songFrom, type Song } from "./editor/music";
import { StickerPanel } from "./editor/StickerPanel";
import { stickerBox } from "./editor/stickers";
import { OverlayBox } from "./editor/OverlayPreview";
import { momentsOf, nextMoment, shownMoments } from "./editor/markers";
import { MarkerLane } from "./editor/MarkerLane";
import { EditorHelpModal, EditorMenuBar, shortcutText, type MenuDef } from "./editor/EditorMenuBar";
import {
  Ruler,
  Lane,
  TrackLink,
  AudioLane,
  OverlayLane,
  StretchLane,
  Readout,
  ClipMasks,
  ClipHandles,
  CutRange,
  GapBlock,
  JoinMark,
  Pieces,
  ZoomBar,
} from "./editor/Timeline";
import { PanelTitle, OverlayInspector } from "./editor/Inspector";
import {
  COLUMNS_ID,
  ROWS_ID,
  SIDE,
  INSPECTOR,
  TIMELINE,
  STAGE_MIN,
  MAIN_MIN,
  HIT_AREA,
  CARD,
  PANEL_HEAD,
  layoutStorage,
  clearSavedLayout,
  ResizeBar,
  EdgeGrip,
} from "./editor/EditorLayout";
import { UnplayableVideoHint, useUnplayableVideo } from "./UnplayableVideoHint";
import { SeekFreezeFrame, useSeekFreeze } from "./SeekFreeze";

interface LaneTrim {
  stream: number;
  edge: "start" | "end";
}

interface FocusDrag {
  fromX: number;
  fromY: number;
  framing: ClipFraming;
  guide: Guide;
}

export interface EditorState {
  dirty: boolean;
  busy: boolean;
  keep: () => Promise<void>;
}

interface Props {
  src: string;
  path: string;
  name: string;
  duration: number;
  busy: boolean;
  paused?: boolean;
  details: ClipDetails | null;
  draft: unknown;
  onCancel: () => void;
  onStateChange?: (state: EditorState) => void;
  onSave: (
    startSeconds: number,
    endSeconds: number,
    levels: TrackLevel[],
    videoStartSeconds: number | null,
    videoEndSeconds: number | null,
  ) => Promise<string | null>;
  t: Translate;
}

const CLICK_SLACK = 3;

const BACK_WHILE_PAUSED = 0.05;

const BACK_WHILE_PLAYING = 1;
const WHOLE_FRAME = { left: 0, top: 0, width: 1, height: 1 };

const effectKind = (effect: Span) => (effect as ClipEffect).kind;

const CONTROLS = "button, input, select, a[href], [role=button], [role=slider], [role=separator], [role=menuitem]";

export function ClipTrimmer({
  src,
  path,
  name,
  duration,
  busy: saving,
  paused = false,
  details,
  draft: found,
  onCancel,
  onStateChange,
  onSave,
  t,
}: Props) {
  const accentColor = useThemeStore((state) => state.accentColor);
  const videoRef = useRef<HTMLVideoElement>(null);
  const { unplayable, onError: onUnplayable, onTimeUpdate: onSilentVideo } = useUnplayableVideo();
  const freeze = useSeekFreeze();
  const standbyRef = useRef<HTMLVideoElement>(null);
  const frameRef = useRef<HTMLDivElement>(null);
  const layerRef = useRef<HTMLDivElement>(null);
  const scaleRef = useRef<HTMLDivElement>(null);
  const { playhead, live, moveTo, follow } = usePlayhead(videoRef);

  const [start, setStart] = useState(0);
  const [end, setEnd] = useState(0);
  const [dragging, setDragging] = useState<"start" | "end" | null>(null);
  const [scrubbing, setScrubbing] = useState(false);

  const [frame, setFrame] = useState({ width: 1920, height: 1080 });
  const ratio = frame.width / frame.height;
  const [framing, setFraming] = useState<ClipFraming>(DEFAULT_FRAMING);
  const [output, setOutput] = useState<ClipOutput>(DEFAULT_OUTPUT);
  const [fades, setFades] = useState<ClipFades>(NO_FADES);
  const [keepTracks, setKeepTracks] = useState(false);
  const [focusDrag, setFocusDrag] = useState<FocusDrag | null>(null);
  const focusMoved = useRef(false);
  const [panel, setPanel] = useState<Panel>(PANELS[0].id);
  const activePanel = PANELS.find((entry) => entry.id === panel) ?? PANELS[0];
  const [menuOpen, setMenuOpen] = useState<string | null>(null);
  const [helpOpen, setHelpOpen] = useState(false);
  const [laneTrim, setLaneTrim] = useState<LaneTrim | null>(null);
  const [markDrag, setMarkDrag] = useState<{ edge: MarkEdge; offset: number } | null>(null);
  const markSavedRef = useRef<() => void>(() => {});
  const [made, setMade] = useState<MadeClip | null>(null);
  const finished = useCallback((clip: MadeClip) => {
    markSavedRef.current();
    setMade(clip);
  }, []);
  const render = useClipRender({ path, onDone: finished, onTrim: onSave, t });
  const busy = saving || render.rendering;

  const lanes = useMemo(() => details?.audioTracks ?? [], [details]);
  const adjustable = useMemo(() => lanes.filter((track) => track.adjustable), [lanes]);
  const movable = useMemo(
    () => lanes.filter((track) => track.adjustable || lanes.length === 1),
    [lanes],
  );

  const [separate, setSeparate] = useState(false);
  const [picture, setPicture] = useState<LaneWindow>(NO_WINDOW);
  const [volumes, setVolumes] = useState<Record<number, number>>({});
  const [windows, setWindows] = useState<Record<number, LaneWindow>>({});

  const [song, setSong] = useState<Song | null>(null);

  const shot = laneWindow(picture, start, end);
  const cuts = useCuts({ playhead, separate, start, end, shot, windows });
  const {
    withMark,
    removed,
    blanked,
    muted,
    lane,
    setLane,
    target,
    kept,
    mark,
    beginMark,
    cancelMark,
    reshapeMark,
    applyMark,
    hushed,
    unremove,
    setTransition,
    setCuts,
    unblank,
    unmute,
  } = cuts;
  const pair = useRef<Pair>({ spare: "off" });
  const [joinedAt, setJoinedAt] = useState<number | null>(null);
  const joined = joinedAt === null ? -1 : removed.findIndex((cut) => cut.startSeconds === joinedAt);

  const fps = frameRate(details?.fps);
  const uncut = useMemo(() => timeView(removed, duration), [duration, removed]);
  const moments = useMemo(
    () => shownMoments(momentsOf(details?.markers, duration), uncut),
    [details?.markers, duration, uncut],
  );
  const cutEdges = useMemo(
    () => [
      0,
      duration,
      ...edgesOf(removed),
      ...edgesOf(blanked),
      ...edgesOf(silenced(muted)),
      ...moments.map((moment) => moment.atSeconds),
    ],
    [blanked, duration, moments, muted, removed],
  );
  const laneEdges = useMemo(
    () =>
      separate
        ? movable.map((track) => {
            const own = laneWindow(windows[track.stream], start, end);
            return { stream: track.stream, from: own.from, to: own.to };
          })
        : [],
    [end, movable, separate, start, windows],
  );
  const overlayStart = useCallback(() => beforeFrame(live.get(), fps), [fps, live]);
  const overlayEdges = useMemo(
    () => [...cutEdges, shot.from, shot.to, playhead],
    [cutEdges, playhead, shot.from, shot.to],
  );
  const speedView = useRef(uncut);
  const speedEdit = useStretches<ClipSpeed>({
    start,
    end,
    view: uncut,
    edges: overlayEdges,
    at: overlayStart,
    scaleRef,
    shown: () => speedView.current,
    pull: (origin, edge, by, shown) => draggedBy(origin as ClipSpeed, edge, by, shown),
  });
  const view = useMemo(() => timeView(removed, duration, speedEdit.list), [duration, removed, speedEdit.list]);
  speedView.current = view;
  const shownSeconds = view.toView(shot.to) - view.toView(shot.from);
  const overlayEdit = useOverlays({
    start,
    end,
    view,
    edges: overlayEdges,
    at: overlayStart,
    frameRef: layerRef,
    scaleRef,
  });
  const zoomEdges = useMemo(() => [...overlayEdges, ...edgesOf(overlayEdit.overlays)], [overlayEdges, overlayEdit.overlays]);
  const zoomEdit = useStretches<ClipZoom>({ start, end, view, edges: zoomEdges, at: overlayStart, scaleRef });
  const effectEdit = useStretches<ClipEffect>({
    start,
    end,
    view,
    edges: zoomEdges,
    at: overlayStart,
    scaleRef,
    group: effectKind,
  });
  const {
    overlays,
    chosen,
    setChosen,
    picked,
    editOverlay,
    addOverlay,
    copyOverlay,
    dropOverlay,
    grabBox,
    grabBar,
  } = overlayEdit;

  const { setChosen: setZoom, chosen: zoomed, drop: dropZoom } = zoomEdit;
  const { setChosen: setSpeed, chosen: slowed, drop: dropSpeed } = speedEdit;
  const { setChosen: setLook, chosen: looked, drop: dropLook } = effectEdit;
  const deselect = useCallback(() => {
    setChosen(null);
    setZoom(null);
    setSpeed(null);
    setLook(null);
    setJoinedAt(null);
  }, [setChosen, setLook, setSpeed, setZoom]);
  useEffect(() => {
    if (chosen === null) return;
    setZoom(null);
    setSpeed(null);
    setLook(null);
    setJoinedAt(null);
  }, [chosen, setLook, setSpeed, setZoom]);
  useEffect(() => {
    if (zoomed === null) return;
    setChosen(null);
    setSpeed(null);
    setLook(null);
    setJoinedAt(null);
  }, [setChosen, setLook, setSpeed, zoomed]);
  useEffect(() => {
    if (slowed === null) return;
    setChosen(null);
    setZoom(null);
    setLook(null);
    setJoinedAt(null);
  }, [setChosen, setLook, setZoom, slowed]);
  useEffect(() => {
    if (looked === null) return;
    setChosen(null);
    setZoom(null);
    setSpeed(null);
    setJoinedAt(null);
  }, [looked, setChosen, setSpeed, setZoom]);
  useEffect(() => {
    if (joinedAt === null) return;
    setChosen(null);
    setZoom(null);
    setSpeed(null);
    setLook(null);
  }, [joinedAt, setChosen, setLook, setSpeed, setZoom]);

  const doc = useMemo(
    () => ({
      overlays,
      start,
      end,
      picture,
      windows,
      volumes,
      framing,
      output,
      zooms: zoomEdit.list,
      speeds: speedEdit.list,
      effects: effectEdit.list,
      fades,
      keepTracks,
      separate,
      music: song ? [song] : [],
      cuts: cuts.snapshot,
    }),
    [cuts.snapshot, effectEdit.list, end, fades, framing, keepTracks, output, overlays, picture, separate, song, speedEdit.list, start, volumes, windows, zoomEdit.list],
  );
  const pristine = useRef(doc);
  if (pristine.current.end === 0) pristine.current = doc;
  const restore = useCallback((saved: typeof doc) => {
    overlayEdit.restore(saved.overlays);
    cuts.restore(saved.cuts);
    setStart(saved.start);
    setEnd(saved.end);
    setPicture(saved.picture);
    setWindows(saved.windows);
    setVolumes(saved.volumes);
    setFraming(saved.framing);
    setOutput(saved.output);
    zoomEdit.restore(saved.zooms);
    speedEdit.restore(saved.speeds);
    effectEdit.restore(saved.effects);
    setFades(saved.fades);
    setKeepTracks(saved.keepTracks);
    setSeparate(saved.separate);
    setSong(songFrom(saved.music));
  }, [cuts.restore, effectEdit.restore, overlayEdit.restore, speedEdit.restore, zoomEdit.restore]);
  const held = paused || helpOpen;
  const history = useEditHistory(doc, restore, !busy, held);
  const { rebase } = history;

  const { resumed, dismiss, keep } = useClipDraft({
    path,
    duration,
    found,
    doc,
    ready: end > 0,
    dirty: history.dirty,
    restore,
  });
  const startOver = useCallback(() => {
    restore(pristine.current);
    dismiss();
  }, [dismiss, restore]);

  useEffect(() => {
    onStateChange?.({ dirty: history.dirty, busy, keep });
  }, [busy, history.dirty, keep, onStateChange]);

  useEffect(() => {
    markSavedRef.current = history.markSaved;
  }, [history.markSaved]);

  const levels: TrackLevel[] = useMemo(
    () =>
      movable.map((track) => {
        const own = laneWindow(windows[track.stream], start, end);
        return {
          stream: track.stream,
          volume: volumes[track.stream] ?? 100,
          offsetSeconds: 0,
          startSeconds: own.start,
          endSeconds: own.end,
        };
      }),
    [end, movable, start, volumes, windows],
  );
  const rebalanced = levels.some(
    (level) =>
      level.volume !== 100 ||
      level.startSeconds !== null ||
      level.endSeconds !== null,
  );

  const result = useMemo(() => {
    const from = separate ? Math.min(shot.from, ...levels.map((level) => level.startSeconds ?? start)) : start;
    const to = separate ? Math.max(shot.to, ...levels.map((level) => level.endSeconds ?? end)) : end;
    return { from, to, seconds: view.toView(to) - view.toView(from) };
  }, [end, levels, separate, shot.from, shot.to, start, view]);
  const inResult = useCallback(
    (seconds: number) => view.toView(seconds) - view.toView(result.from),
    [result.from, view],
  );
  const loudness = useCallback(
    (seconds: number) => fadeLevel(fades, result.seconds, inResult(seconds)),
    [fades, inResult, result.seconds],
  );
  const swell = useCallback(
    (seconds: number) => fadeSteps(fades, result.seconds, inResult(seconds)),
    [fades, inResult, result.seconds],
  );

  const rate = useCallback((seconds: number) => rateAt(speedEdit.list, seconds), [speedEdit.list]);

  const joins = useMemo(
    () => findJoins(removed, view, speedEdit.list, result.from, result.to, { from: shot.from, to: shot.to }),
    [removed, result.from, result.to, shot.from, shot.to, speedEdit.list, view],
  );
  const scene = useMemo(
    (): Scene => ({
      joins,
      view,
      zooms: zoomEdit.list,
      effects: effectEdit.list,
      visible: (framing.backdrop ? null : guideFor(framing, ratio)) ?? WHOLE_FRAME,
    }),
    [effectEdit.list, framing, joins, ratio, view, zoomEdit.list],
  );
  const windowAt = useCallback(
    (seconds: number) =>
      shownBy(scene, pair.current.spare === "leading" ? "spare" : "main", pair.current, seconds).picture,
    [scene],
  );
  const met = useSyncExternalStore(live.subscribe, () => {
    if (pair.current.spare === "off") return -1;
    const meeting = meetingAt(joins, view, live.get());
    return meeting && needsBoth(meeting.join.kind) ? joins.indexOf(meeting.join) : -1;
  });

  const previewState = useTrimPreview({
    path,
    video: videoRef,
    standby: standbyRef,
    levels,
    muted,
    swell,
    speeds: speedEdit.list,
    joins,
    view,
    pair,
    active: adjustable.length > 0,
  });

  const { playing, buffering, toggle: preview, settle } = usePlayback({
    video: videoRef,
    standby: standbyRef,
    start,
    end,
    removed,
    quiet: hushed,
    ownsSound: previewState !== "live",
    loudness,
    rate,
    joins,
    view,
    pair,
    onTime: follow,
  });

  const media = useClipMedia(
    [
      ...(song ? [{ kind: "song" as const, file: song.file }] : []),
      ...overlays.flatMap((overlay) =>
        overlay.kind === "sticker" ? [{ kind: "picture" as const, file: overlay.image }] : [],
      ),
    ],
    t,
  );
  const pictureOf = (overlay: ClipOverlay | null) =>
    overlay?.kind === "sticker" ? media.paths[overlay.image] : undefined;
  const motionOf = (overlay: ClipOverlay) =>
    overlay.kind === "sticker" ? media.motions[overlay.image] : undefined;
  const stickerClock = useMemo(() => ({ live, view, fps, from: shot.from }), [fps, live, shot.from, view]);
  const lostSticker = overlays.findIndex((overlay) => pictureOf(overlay) === null);
  const addPicture = useCallback(
    (made: ClipMediaFile) => addOverlay({ kind: "sticker", image: made.file }, stickerBox(made.size, ratio)),
    [addOverlay, ratio],
  );
  const songPath = song ? media.paths[song.file] : null;
  const songMissing = song !== null && songPath === null;
  const music = useMusicPreview({
    song,
    path: songPath ?? null,
    video: videoRef,
    standby: standbyRef,
    live,
    view,
    stretch: result,
    loudness,
  });
  const pickSong = useCallback(
    () =>
      void media.pick("song", t("clips.editor.music"), (picked) =>
        setSong((current) => newSong(picked, current)),
      ),
    [media.pick, t],
  );
  const editSong = useCallback(
    (patch: Partial<Song>) => setSong((current) => current && { ...current, ...patch }),
    [],
  );

  const drawn = movable.length > 0 ? movable : lanes;

  const link = useCallback(
    (apart: boolean) => {
      setSeparate(apart);
      if (apart) {
        const kept = { start: start > 0 ? tidy(start) : null, end: end < duration ? tidy(end) : null };
        setPicture({ start: tidy(start), end: tidy(end) });
        setWindows(Object.fromEntries(movable.map((track) => [track.stream, kept])));
        setStart(0);
        setEnd(duration);
        return;
      }
      setStart(shot.from);
      setEnd(shot.to);
      setPicture(NO_WINDOW);
      setWindows(Object.fromEntries(movable.map((track) => [track.stream, NO_WINDOW])));
    },
    [duration, end, movable, shot.from, shot.to, start],
  );

  useEffect(() => {
    if (duration > 0) setEnd((current) => (current === 0 ? duration : Math.min(current, duration)));
    rebase();
  }, [duration, rebase]);

  const filmstrip = useFilmstrip(src, duration);

  const seek = useCallback(
    (seconds: number) => {
      settle();
      const video = videoRef.current;
      if (video) video.currentTime = Math.max(0, Math.min(seconds, duration));
    },
    [duration, settle],
  );

  const jump = useCallback(
    (to: number) => {
      const at = Math.min(Math.max(to, start), end);
      seek(at);
      moveTo(at);
    },
    [end, moveTo, seek, start],
  );

  const viewAt = useCallback(
    (clientX: number) => {
      const scale = scaleRef.current;
      if (!scale || view.length <= 0) return 0;
      const rect = scale.getBoundingClientRect();
      return Math.max(0, Math.min(1, (clientX - rect.left) / rect.width)) * view.length;
    },
    [view],
  );

  const secondsAt = useCallback((clientX: number) => view.fromView(viewAt(clientX)), [view, viewAt]);

  const snapView = useCallback(
    (seconds: number[], targets: number[], event: { shiftKey: boolean }) => {
      const width = scaleRef.current?.getBoundingClientRect().width ?? 0;
      if (event.shiftKey || width <= 0) return 0;
      return snapOffset(seconds, targets.map(view.toView), (SNAP_PIXELS / width) * view.length);
    },
    [view],
  );

  const snappedAt = useCallback(
    (event: PointerEvent, targets: number[]) => {
      const at = viewAt(event.clientX);
      return view.fromView(at + snapView([at], targets, event));
    },
    [snapView, view, viewAt],
  );

  const scrubTo = useCallback(
    (clientX: number) => {
      const seconds = secondsAt(clientX);
      seek(seconds);
      moveTo(seconds);
    },
    [moveTo, secondsAt, seek],
  );

  useWindowDrag(
    scrubbing,
    (event) => scrubTo(event.clientX),
    () => setScrubbing(false),
  );

  const placeEdge = useCallback(
    (which: "start" | "end", seconds: number) => {
      if (separate) {
        const next =
          which === "start"
            ? clamp(seconds, start, shot.to - MIN_LENGTH)
            : clamp(seconds, shot.from + MIN_LENGTH, end);
        setPicture(
          which === "start"
            ? { start: tidy(next), end: shot.end }
            : { start: shot.start, end: tidy(next) },
        );
        return next;
      }
      if (which === "start") {
        const next = Math.max(0, Math.min(seconds, end - MIN_LENGTH));
        setStart(next);
        return next;
      }
      const next = Math.min(duration, Math.max(seconds, start + MIN_LENGTH));
      setEnd(next);
      return next;
    },
    [duration, end, separate, shot.end, shot.from, shot.start, shot.to, start],
  );

  const moveHandle = useCallback(
    (which: "start" | "end", seconds: number) => seek(placeEdge(which, seconds)),
    [placeEdge, seek],
  );

  useWindowDrag(
    dragging,
    (event, dragging) =>
      moveHandle(
        dragging,
        snappedAt(event, [
          ...cutEdges,
          ...edgesOf(overlays),
          ...laneEdges.flatMap((other) => [other.from, other.to]),
        ]),
      ),
    () => setDragging(null),
  );

  const trimTrack = useCallback(
    (stream: number, edge: "start" | "end", seconds: number) => {
      setWindows((current) => {
        const own = laneWindow(current[stream], start, end);
        return {
          ...current,
          [stream]:
            edge === "start"
              ? { start: tidy(clamp(seconds, start, own.to - MIN_LENGTH)), end: own.end }
              : { start: own.start, end: tidy(clamp(seconds, own.from + MIN_LENGTH, end)) },
        };
      });
    },
    [end, start],
  );

  useWindowDrag(
    laneTrim,
    (event, laneTrim) =>
      trimTrack(
        laneTrim.stream,
        laneTrim.edge,
        snappedAt(event, [
          ...cutEdges,
          ...edgesOf(overlays),
          shot.from,
          shot.to,
          playhead,
          ...laneEdges
            .filter((other) => other.stream !== laneTrim.stream)
            .flatMap((other) => [other.from, other.to]),
        ]),
      ),
    () => setLaneTrim(null),
  );

  useWindowDrag(
    markDrag,
    (event, markDrag) => {
      const at = viewAt(event.clientX) - markDrag.offset;
      const length = mark ? view.toView(mark.endSeconds) - view.toView(mark.startSeconds) : 0;
      const pull = snapView(
        markDrag.edge === "move" ? [at, at + length] : [at],
        [...cutEdges, ...edgesOf(overlays), shot.from, shot.to, playhead],
        event,
      );
      reshapeMark(markDrag.edge, view.fromView(at + pull));
    },
    () => setMarkDrag(null),
  );

  const grabMark = useCallback(
    (edge: MarkEdge, clientX: number) =>
      setMarkDrag({ edge, offset: edge === "move" && mark ? viewAt(clientX) - view.toView(mark.startSeconds) : 0 }),
    [mark, view, viewAt],
  );

  const save = useCallback(() => {
    if (!withMark) {
      toast(t("clips.editor.cut.too_little"), { id: "clip-cut-hint" });
      return;
    }
    const heard = song !== null && song.volume > 0 ? song : null;
    if (heard && songMissing && output.format === "mp4") {
      setPanel("audio");
      toast.error(t("clips.editor.media.song_gone"), { id: "clip-song-gone" });
      return;
    }
    if (lostSticker >= 0) {
      setChosen(lostSticker);
      toast.error(t("clips.editor.media.picture_gone"), { id: "clip-picture-gone" });
      return;
    }
    const { from, to } = result;
    render.save({
      overlays,
      ...framing,
      start: from,
      end: to,
      levels,
      videoStart: shot.from > from ? shot.from : null,
      videoEnd: shot.to < to ? shot.to : null,
      removed: withMark.removed,
      blanked: withMark.blanked,
      hushed: silenced(withMark.muted),
      zooms: zoomEdit.list,
      speeds: speedEdit.list,
      effects: effectEdit.list,
      fades,
      keepTracks: keepsTracks(keepTracks, output, adjustable.length),
      output,
      song: heard,
    });
  }, [adjustable, effectEdit.list, fades, framing, keepTracks, levels, lostSticker, output, overlays, render.save, result, setChosen, shot.from, shot.to, song, songMissing, speedEdit.list, t, withMark, zoomEdit.list]);

  const keyboardFocus = useRef(false);

  useEffect(() => {
    const pointer = () => {
      keyboardFocus.current = false;
    };
    const key = (event: KeyboardEvent) => {
      if (event.key === "Tab") keyboardFocus.current = true;
      if (event.key !== " " || event.ctrlKey || event.metaKey || event.altKey) return;
      if (held || typing() || useGlobalModalStore.getState().modals.length > 0) return;
      if (keyboardFocus.current && event.target instanceof Element && event.target.closest(CONTROLS)) return;
      event.preventDefault();
      event.stopPropagation();
      if (!event.repeat) preview();
    };
    window.addEventListener("pointerdown", pointer, true);
    window.addEventListener("keydown", key, true);
    return () => {
      window.removeEventListener("pointerdown", pointer, true);
      window.removeEventListener("keydown", key, true);
    };
  }, [held, preview]);

  const cutHint = useCallback(() => toast(t("clips.editor.cut.too_little"), { id: "clip-cut-hint" }), [t]);

  const toggleMark = useCallback(() => {
    if (mark) cancelMark();
    else if (!beginMark()) cutHint();
  }, [beginMark, cancelMark, cutHint, mark]);

  const removeMark = useCallback(() => {
    if (!applyMark()) cutHint();
  }, [applyMark, cutHint]);

  useEffect(() => {
    const key = (event: KeyboardEvent) => {
      if (event.ctrlKey || event.metaKey || event.altKey) return;
      if (busy || held || typing() || useGlobalModalStore.getState().modals.length > 0) return;
      if (event.key === "Delete" || event.key === "Backspace") {
        if (mark) {
          event.preventDefault();
          removeMark();
        } else if (chosen !== null) {
          event.preventDefault();
          dropOverlay(chosen);
        } else if (zoomed !== null) {
          event.preventDefault();
          dropZoom(zoomed);
        } else if (slowed !== null) {
          event.preventDefault();
          dropSpeed(slowed);
        } else if (looked !== null) {
          event.preventDefault();
          dropLook(looked);
        } else if (joinedAt !== null) {
          event.preventDefault();
          setTransition(joinedAt, null);
        }
        return;
      }
      if (event.key === "Escape") {
        if (mark) {
          event.preventDefault();
          cancelMark();
        } else if (chosen !== null || zoomed !== null || slowed !== null || looked !== null || joinedAt !== null) {
          event.preventDefault();
          deselect();
        }
        return;
      }
      if (event.key.toLowerCase() !== "s" || event.shiftKey || event.repeat) return;
      event.preventDefault();
      toggleMark();
    };
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, [busy, cancelMark, chosen, deselect, dropLook, dropOverlay, dropSpeed, dropZoom, held, joinedAt, looked, mark, removeMark, setTransition, slowed, toggleMark, zoomed]);

  const setEdge = useCallback(
    (which: "start" | "end") => {
      const at = live.get();
      const seconds = which === "start" ? beforeFrame(at, fps) : Math.min(duration, afterFrame(at, fps));
      if (mark) {
        reshapeMark(which, seconds);
        return;
      }
      const own = separate && typeof lane === "number" ? laneWindow(windows[lane], start, end) : null;
      const from = own?.from ?? shot.from;
      const to = own?.to ?? shot.to;
      if (which === "start" ? seconds > to - MIN_LENGTH : seconds < from + MIN_LENGTH) {
        cutHint();
        return;
      }
      if (own && typeof lane === "number") trimTrack(lane, which, seconds);
      else placeEdge(which, seconds);
    },
    [cutHint, duration, end, fps, lane, live, mark, placeEdge, reshapeMark, separate, shot.from, shot.to, start, trimTrack, windows],
  );

  const step = useCallback(
    (by: 1 | -1, whole = false) => {
      if (playing) preview();
      const at = live.get();
      const next = whole ? view.shift(at, by) : stepFrame(view, at, fps, by);
      const inside = Math.min(Math.max(next, 0), duration);
      seek(inside);
      moveTo(inside);
    },
    [duration, fps, live, moveTo, playing, preview, seek, view],
  );

  const goTo = useCallback(
    (seconds: number) => {
      seek(seconds);
      moveTo(seconds);
    },
    [moveTo, seek],
  );

  const goToMoment = useCallback(
    (by: 1 | -1) => {
      const moment = nextMoment(moments, live.get(), by, playing ? BACK_WHILE_PLAYING : BACK_WHILE_PAUSED);
      if (moment) goTo(moment.atSeconds);
    },
    [goTo, live, moments, playing],
  );

  const spreadOverlay = useCallback(
    (index: number) => editOverlay(index, { startSeconds: start, endSeconds: end }),
    [editOverlay, end, start],
  );

  useTransportKeys({
    blocked: held || menuOpen !== null,
    busy,
    onFrame: step,
    onSecond: (by) => step(by, true),
    onStart: () => jump(start),
    onEnd: () => jump(end),
    onSetEdge: setEdge,
    onDuplicate: () => {
      if (chosen !== null) copyOverlay(chosen);
    },
    onMoment: goToMoment,
  });

  const showJoin = useCallback(
    (index: number) => {
      const cut = removed[index];
      if (!cut) return;
      setJoinedAt(cut.startSeconds);
      if (!playing) jump(cut.endSeconds);
    },
    [jump, playing, removed],
  );

  const joinSpread = useMemo(() => {
    const cut = removed[joined];
    const inside = removed.filter(({ startSeconds, endSeconds }) => startSeconds > result.from && endSeconds < result.to);
    if (!cut || inside.length < 2) return null;
    const { cuts: next, changed, skipped } = spreadTransition(
      removed,
      cut.transition ?? null,
      view,
      speedEdit.list,
      result.from,
      result.to,
    );
    return {
      ready: changed > 0,
      onSpread: () => {
        setCuts(next);
        if (skipped > 0) toast(t("clips.editor.join.everywhere_short"), { id: "clip-effect-hint" });
      },
    };
  }, [joined, removed, result.from, result.to, setCuts, speedEdit.list, t, view]);

  const addJoin = useCallback(() => {
    const at = view.toView(live.get());
    const apart = (cut: Span) => Math.abs(view.toView(cut.endSeconds) - at);
    const inside = removed.filter((cut) => cut.startSeconds > result.from && cut.endSeconds < result.to);
    const nearest = [...inside].sort((a, b) => apart(a) - apart(b))[0];
    const index = removed.indexOf(nearest);
    if (!nearest || longestTransition(removed, index, "black", view, speedEdit.list, result.from, result.to) === 0) {
      toast(t("clips.editor.effects.no_room"), { id: "clip-effect-hint" });
      return;
    }
    if (!nearest.transition) setTransition(nearest.startSeconds, NEW_TRANSITION);
    showJoin(index);
  }, [live, removed, result.from, result.to, setTransition, showJoin, speedEdit.list, t, view]);

  const canSave = !busy && kept >= MIN_LENGTH && shownSeconds >= MIN_LENGTH;

  const [timelineShown, setTimelineShown] = useState(true);
  const sidePanel = usePanelRef();
  const inspectorPanel = usePanelRef();
  const timelinePanel = usePanelRef();
  const columnsLayout = useDefaultLayout({
    id: COLUMNS_ID,
    storage: layoutStorage,
    onlySaveAfterUserInteractions: true,
  });
  const rowsLayout = useDefaultLayout({
    id: ROWS_ID,
    storage: layoutStorage,
    onlySaveAfterUserInteractions: true,
  });

  const timelineCard = useRef<HTMLElement>(null);
  const timelineBody = useRef<HTMLDivElement>(null);
  const timelineContent = useRef<HTMLDivElement>(null);
  const lanesScroll = useRef<HTMLDivElement>(null);
  const timelineZoom = useTimelineZoom(lanesScroll, scaleRef);
  const timelineSized = useRef(rowsLayout.defaultLayout !== undefined);
  const gripping = useRef(false);

  const fitTimeline = useCallback(() => {
    const handle = timelinePanel.current;
    const card = timelineCard.current;
    const body = timelineBody.current;
    const content = timelineContent.current;
    if (!handle || !card || !body || !content || handle.isCollapsed()) return;
    handle.resize(Math.max(TIMELINE.min, card.offsetHeight - body.offsetHeight + content.offsetHeight));
  }, [timelinePanel]);

  useEffect(() => {
    const content = timelineContent.current;
    if (!content) return;
    const observer = new ResizeObserver(() => {
      if (!timelineSized.current) fitTimeline();
    });
    observer.observe(content);
    return () => observer.disconnect();
  }, [fitTimeline]);

  const inspecting =
    picked !== null ||
    zoomEdit.picked !== null ||
    speedEdit.picked !== null ||
    effectEdit.picked !== null ||
    joined >= 0;

  useLayoutEffect(() => {
    const handle = inspectorPanel.current;
    if (!handle) return;
    if (inspecting) handle.expand();
    else handle.collapse();
  }, [inspecting, inspectorPanel]);

  const resetLayout = useCallback(() => {
    clearSavedLayout();
    timelineSized.current = false;
    if (timelinePanel.current?.isCollapsed()) timelinePanel.current.expand();
    sidePanel.current?.resize(SIDE.default);
    if (inspecting) inspectorPanel.current?.resize(INSPECTOR.default);
    fitTimeline();
  }, [fitTimeline, inspecting, inspectorPanel, sidePanel, timelinePanel]);

  const toggleTimeline = useCallback(() => {
    const handle = timelinePanel.current;
    if (!handle) return;
    if (!handle.isCollapsed()) {
      handle.collapse();
      return;
    }
    handle.expand();
    if (!timelineSized.current) fitTimeline();
  }, [fitTimeline, timelinePanel]);

  useEffect(() => {
    const key = (event: KeyboardEvent) => {
      if (!(event.ctrlKey || event.metaKey) || event.altKey || event.shiftKey) return;
      if (event.key.toLowerCase() !== "s") return;
      event.preventDefault();
      if (!canSave || held || typing() || useGlobalModalStore.getState().modals.length > 0) return;
      void save();
    };
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, [canSave, held, save]);

  const menus: MenuDef[] = [
    {
      id: "file",
      label: t("clips.editor.menu.file"),
      sections: [
        [
          {
            id: "save",
            label: t("clips.trim.save"),
            icon: "solar:check-circle-bold",
            shortcut: shortcutText("S", t),
            disabled: !canSave,
            onSelect: () => void save(),
          },
          {
            id: "reveal",
            label: t("clips.gallery.reveal"),
            icon: "solar:folder-with-files-bold",
            onSelect: () =>
              void revealClip(path).catch((e) => toast.error(parseErrorMessage(e))),
          },
        ],
        [
          {
            id: "close",
            label: t("common.close"),
            icon: "solar:close-circle-bold",
            disabled: busy,
            onSelect: onCancel,
          },
        ],
      ],
    },
    {
      id: "edit",
      label: t("clips.editor.menu.edit"),
      sections: [
        [
          {
            id: "undo",
            label: t("clips.editor.transport.undo"),
            icon: "solar:undo-left-bold",
            shortcut: shortcutText("Z", t),
            disabled: !history.canUndo,
            onSelect: history.undo,
          },
          {
            id: "redo",
            label: t("clips.editor.transport.redo"),
            icon: "solar:undo-right-bold",
            shortcut: shortcutText("Y", t),
            disabled: !history.canRedo,
            onSelect: history.redo,
          },
        ],
        [
          {
            id: "mark",
            label: t("clips.editor.cut.start"),
            icon: "solar:scissors-square-bold",
            shortcut: "S",
            disabled: busy,
            onSelect: toggleMark,
          },
          {
            id: "set_start",
            label: t("clips.editor.transport.set_start"),
            icon: "solar:skip-previous-bold",
            shortcut: "I",
            disabled: busy,
            onSelect: () => setEdge("start"),
          },
          {
            id: "set_end",
            label: t("clips.editor.transport.set_end"),
            icon: "solar:skip-next-bold",
            shortcut: "O",
            disabled: busy,
            onSelect: () => setEdge("end"),
          },
        ],
        [
          {
            id: "duplicate",
            label: t("clips.editor.overlay.duplicate"),
            icon: "solar:copy-bold",
            shortcut: shortcutText("D", t),
            disabled: busy || chosen === null,
            onSelect: () => {
              if (chosen !== null) copyOverlay(chosen);
            },
          },
        ],
      ],
    },
    {
      id: "view",
      label: t("clips.editor.menu.view"),
      sections: [
        PANELS.map((entry) => ({
          id: entry.id,
          label: t(entry.label),
          checked: panel === entry.id,
          onSelect: () => setPanel(entry.id),
        })),
        [
          {
            id: "zoom_in",
            label: t("clips.editor.menu.zoom_in"),
            shortcut: shortcutText("+", t),
            disabled: !timelineZoom.canZoomIn,
            onSelect: timelineZoom.zoomIn,
          },
          {
            id: "zoom_out",
            label: t("clips.editor.menu.zoom_out"),
            shortcut: shortcutText("-", t),
            disabled: !timelineZoom.canZoomOut,
            onSelect: timelineZoom.zoomOut,
          },
          {
            id: "zoom_fit",
            label: t("clips.editor.menu.zoom_fit"),
            shortcut: shortcutText("0", t),
            disabled: !timelineZoom.canZoomOut,
            onSelect: timelineZoom.fit,
          },
        ],
        [
          {
            id: "moment_next",
            label: t("clips.editor.marker.next"),
            icon: "solar:flag-bold",
            shortcut: "M",
            disabled: moments.length === 0,
            onSelect: () => goToMoment(1),
          },
          {
            id: "moment_previous",
            label: t("clips.editor.marker.previous"),
            icon: "solar:flag-bold",
            shortcut: t("clips.editor.marker.shift", { key: "M" }),
            disabled: moments.length === 0,
            onSelect: () => goToMoment(-1),
          },
        ],
        [
          {
            id: "timeline",
            label: t("clips.editor.menu.show_timeline"),
            checked: timelineShown,
            onSelect: toggleTimeline,
          },
        ],
        [
          {
            id: "reset",
            label: t("clips.editor.menu.reset_layout"),
            icon: "solar:restart-bold",
            onSelect: resetLayout,
          },
        ],
      ],
    },
    {
      id: "help",
      label: t("clips.editor.menu.help"),
      sections: [
        [
          {
            id: "how",
            label: t("clips.editor.menu.how"),
            icon: "solar:question-circle-bold",
            onSelect: () => setHelpOpen(true),
          },
        ],
      ],
    },
  ];

  const framingZoom = zoomEdit.picked !== null && !playing;
  const guide = framing.backdrop || framingZoom ? null : guideFor(framing, ratio);

  useWindowDrag(
    focusDrag,
    (event, focusDrag) => {
      const rect = frameRef.current?.getBoundingClientRect();
      if (!rect || rect.width === 0 || rect.height === 0) return;
      const byX = event.clientX - focusDrag.fromX;
      const byY = event.clientY - focusDrag.fromY;
      if (Math.abs(byX) + Math.abs(byY) > CLICK_SLACK) focusMoved.current = true;
      if (!focusMoved.current) return;
      const focus = movedFocus(focusDrag.framing, focusDrag.guide, byX / rect.width, byY / rect.height);
      setFraming((current) => ({ ...current, ...focus }));
    },
    () => setFocusDrag(null),
  );

  const exportPercent = render.percent;

  const clipMasks = (from: number, to: number) => (
    <ClipMasks from={from} to={to} color={accentColor.value} view={view} />
  );

  const clipHandles = (from: number, to: number) => (
    <ClipHandles
      from={from}
      to={to}
      dragging={dragging}
      color={accentColor.value}
      disabled={busy}
      view={view}
      onGrab={setDragging}
      onMove={moveHandle}
      t={t}
    />
  );

  const cutRange = (inset: string) =>
    mark && (
      <CutRange
        span={mark}
        color={accentColor.value}
        dragging={markDrag?.edge ?? null}
        view={view}
        label={t("clips.editor.cut.label")}
        startLabel={t("clips.editor.cut.handle_start")}
        endLabel={t("clips.editor.cut.handle_end")}
        className={inset}
        onGrab={grabMark}
        onNudge={(edge, by) => reshapeMark(edge, view.shift(edge === "start" ? mark.startSeconds : mark.endSeconds, by))}
      />
    );

  const gapBlock = (span: Span, key: number, onRestore: () => void) => (
    <GapBlock
      key={key}
      span={span}
      disabled={busy}
      view={view}
      onRestore={onRestore}
      t={t}
    />
  );

  const sideArt = (role: "main" | "spare") => {
    const { seconds } = shownBy(scene, role, pair.current, live.get());
    return overlays.map((overlay, index) => (
      <OverlayBox
        key={index}
        overlay={overlay}
        frame={frame}
        picture={pictureOf(overlay)}
        motion={motionOf(overlay)}
        clock={stickerClock}
        active={false}
        clean
        visible={seconds >= overlay.startSeconds && seconds < overlay.endSeconds}
        color={accentColor.value}
        label=""
        disabled
        onPick={() => undefined}
        onGrab={() => undefined}
      />
    ));
  };

  const laneMarks = (owner: PartLane, gaps: Span[], restore: (index: number) => void) => (
    <div className="pointer-events-none absolute inset-0">
      {gaps.map((span, index) => gapBlock(span, index, () => restore(index)))}
      {target === owner && cutRange("inset-y-0")}
    </div>
  );

  return (
    <WindowFrame className="select-none [&_button_svg]:pointer-events-none [&_input]:select-text [&_textarea]:select-text">
      <header
        data-tauri-drag-region
        className="relative flex h-11 shrink-0 select-none items-center gap-3 border-b border-white/5 bg-black/40 pl-4 pr-2"
      >
        <Icon
          icon="solar:videocamera-record-bold"
          className="pointer-events-none h-4 w-4 shrink-0"
          style={{ color: accentColor.value }}
        />
        <EditorMenuBar menus={menus} open={menuOpen} onOpenChange={setMenuOpen} />
        <div
          data-tauri-drag-region
          className="pointer-events-none flex h-full min-w-0 flex-1 items-center"
        >
          <span
            className="truncate font-minecraft text-xs normal-case tracking-wider"
            style={{ color: accentColor.value }}
          >
            {name}
          </span>
        </div>

        <div className="flex items-center gap-1">
          <WindowButton
            icon="mdi:minus"
            label={t("window.minimize")}
            onClick={() => void getCurrentWindow().minimize()}
          />
          <WindowButton
            icon="mdi:checkbox-blank-outline"
            iconClassName="h-3.5 w-3.5"
            label={t("window.maximize")}
            onClick={() => void getCurrentWindow().toggleMaximize()}
          />
          <WindowButton
            icon="mdi:close"
            label={t("window.close")}
            danger
            disabled={busy}
            onClick={onCancel}
          />
        </div>

        {render.rendering && (
          <span className="pointer-events-none absolute inset-x-0 bottom-0 h-0.5 bg-white/10">
            <span
              className={cn(
                "block h-full transition-[width] duration-200",
                exportPercent === null && "w-1/3 animate-pulse",
              )}
              style={{
                backgroundColor: accentColor.value,
                width: exportPercent === null ? undefined : `${Math.max(2, exportPercent)}%`,
              }}
            />
          </span>
        )}
      </header>

      {helpOpen && <EditorHelpModal onClose={() => setHelpOpen(false)} t={t} />}

      {resumed && !made && (
        <NoticeBar
          icon="solar:history-bold"
          color={accentColor.value}
          text={t("clips.editor.draft.resumed")}
          onDismiss={dismiss}
          t={t}
        >
          <Button variant="secondary" size="xs" disabled={busy} onClick={startOver}>
            {t("clips.editor.draft.start_over")}
          </Button>
        </NoticeBar>
      )}

      {made && (
        <ResultBar
          made={made}
          color={accentColor.value}
          disabled={busy}
          onDismiss={() => setMade(null)}
          t={t}
        />
      )}

      <div className="flex min-h-0 flex-1 flex-col p-1.5">
        <Group
          id={ROWS_ID}
          orientation="vertical"
          className="min-h-0 flex-1"
          defaultLayout={rowsLayout.defaultLayout}
          onLayoutChanged={(layout, meta) => {
            const byUser = meta.isUserInteraction || gripping.current;
            if (byUser) timelineSized.current = true;
            rowsLayout.onLayoutChanged(layout, { ...meta, isUserInteraction: byUser });
          }}
          resizeTargetMinimumSize={HIT_AREA}
        >
          <LayoutPanel id="stage" minSize={STAGE_MIN} className="flex flex-col" style={{ overflow: "hidden" }}>
            <div className="flex min-h-0 flex-1 gap-1.5">
              <nav className="custom-scrollbar flex w-[6.5rem] shrink-0 flex-col gap-1 overflow-y-auto overflow-x-hidden rounded-[var(--border-radius)] border border-white/10 bg-black/30 p-1">
                {PANELS.map((entry) => (
                  <button
                    key={entry.id}
                    type="button"
                    onClick={() => setPanel(entry.id)}
                    aria-pressed={panel === entry.id}
                    className={cn(
                      "flex w-full shrink-0 flex-col items-center gap-1.5 rounded border px-0.5 py-2.5 transition-colors",
                      panel === entry.id
                        ? "border-white/20 bg-white/10 text-white"
                        : "border-transparent text-white/60 hover:bg-white/5 hover:text-white",
                    )}
                  >
                    <Icon
                      icon={entry.icon}
                      className="h-5 w-5"
                      style={panel === entry.id ? { color: accentColor.value } : undefined}
                    />
                    <span className="w-full text-center font-minecraft text-[10px] leading-tight [overflow-wrap:anywhere]">
                      {t(entry.label)}
                    </span>
                  </button>
                ))}
              </nav>

              <Group
                id={COLUMNS_ID}
                orientation="horizontal"
                className="min-w-0 flex-1"
                style={{ height: "auto" }}
                defaultLayout={columnsLayout.defaultLayout}
                onLayoutChanged={columnsLayout.onLayoutChanged}
                resizeTargetMinimumSize={HIT_AREA}
              >
                <LayoutPanel
                  id="panel"
                  panelRef={sidePanel}
                  defaultSize={SIDE.default}
                  minSize={SIDE.min}
                  maxSize={SIDE.max}
                  groupResizeBehavior="preserve-pixel-size"
                  className="flex"
                  style={{ overflow: "hidden" }}
                >
                  <aside className={CARD}>
                    <PanelTitle color={accentColor.value}>{t(activePanel.label)}</PanelTitle>
                    <div className="custom-scrollbar flex min-h-0 flex-1 flex-col gap-4 overflow-y-auto p-4">
                      <p className="font-minecraft text-xs leading-relaxed text-white/50">
                        {t(activePanel.hint)}
                      </p>
                      {panel === "tools" && (
                        <div className="flex flex-col gap-2">
                          {TOOLS.map((tool) => (
                            <button
                              key={tool.seed.kind}
                              type="button"
                              onClick={() =>
                                addOverlay(
                                  tool.seed.kind === "text"
                                    ? { ...tool.seed, content: t("clips.editor.overlay.text_default") }
                                    : tool.seed,
                                )
                              }
                              disabled={busy}
                              className={cn(
                                "group flex items-center gap-2 rounded border border-white/10 bg-black/30 px-2.5 py-2 text-left font-minecraft text-xs leading-tight text-white/80 transition-colors",
                                busy ? "cursor-not-allowed opacity-40" : "hover:border-white/20 hover:bg-white/5 hover:text-white",
                              )}
                            >
                              <Icon icon={tool.icon} className="h-4 w-4 shrink-0 text-white/60" />
                              <span className="min-w-0 flex-1 break-words">{t(tool.label)}</span>
                              <Icon
                                icon="solar:add-circle-bold"
                                className={cn("h-4 w-4 shrink-0 text-white/30", !busy && "group-hover:text-white/70")}
                              />
                            </button>
                          ))}
                          <StickerPanel
                            disabled={busy || media.picking}
                            onPick={(name) => void media.adopt(() => addClipSticker(name), addPicture)}
                            onOwn={() => void media.pick("picture", t("clips.editor.stickers"), addPicture)}
                            t={t}
                          />
                        </div>
                      )}

                      {panel === "effects" && (
                        <EffectsPanel
                          fades={fades}
                          cuts={removed.length}
                          disabled={busy}
                          onZoom={() => {
                            if (!zoomEdit.add(NEW_ZOOM)) toast(t("clips.editor.effects.no_room"), { id: "clip-effect-hint" });
                          }}
                          onSpeed={() => {
                            if (!speedEdit.add(NEW_SPEED)) toast(t("clips.editor.effects.no_room"), { id: "clip-effect-hint" });
                          }}
                          onJoin={addJoin}
                          onLook={(kind) => {
                            const { strength, seconds } = effectInfo(kind);
                            const added = effectEdit.add({ kind, strength }, seconds, kind === "flash" ? 0 : EASE_SECONDS);
                            if (!added) {
                              toast(t("clips.editor.effects.no_room"), { id: "clip-effect-hint" });
                              return;
                            }
                            const now = live.get();
                            const clearest = clearestMoment(added, now);
                            if (!playing && clearest !== now) jump(view.fromView(view.toView(clearest)));
                          }}
                          onFades={(patch) => setFades((current) => ({ ...current, ...patch }))}
                          t={t}
                        />
                      )}

                      {panel === "audio" && (
                        <>
                          {adjustable.length === 0 ? (
                            <p className="font-minecraft text-xs leading-relaxed text-white/50">
                              {t("clips.editor.audio.none")}
                            </p>
                          ) : (
                            <>
                              {adjustable.map((track) => (
                                <TrackLevelControl
                                  key={track.stream}
                                  track={track}
                                  name={trackName(track.label, t)}
                                  volume={volumes[track.stream] ?? 100}
                                  onChange={(volume) =>
                                    setVolumes((current) => ({ ...current, [track.stream]: volume }))
                                  }
                                  disabled={busy}
                                  t={t}
                                />
                              ))}
                              <p className="font-minecraft text-xs leading-relaxed text-white/50">
                                {previewState === "live"
                                  ? t("clips.trim.levels.live")
                                  : previewState === "loading"
                                    ? t("clips.trim.levels.preparing")
                                    : rebalanced
                                      ? t("clips.trim.levels.rebuilt")
                                      : t("clips.trim.levels.untouched")}
                              </p>
                            </>
                          )}
                          <p className="font-minecraft text-xs leading-relaxed text-white/40">
                            {t("clips.editor.audio.shift")}
                          </p>
                          <MusicPanel
                            song={song}
                            missing={songMissing}
                            unplayable={music.failed}
                            length={music.length}
                            seconds={view.toView(result.to) - view.toView(result.from)}
                            gif={output.format === "gif"}
                            color={accentColor.value}
                            disabled={busy || media.picking}
                            onPick={pickSong}
                            onChange={editSong}
                            onRemove={() => setSong(null)}
                            t={t}
                          />
                        </>
                      )}

                      {panel === "format" && (
                        <FramingPanel
                          framing={framing}
                          ratio={ratio}
                          video={videoRef}
                          live={live}
                          zooms={zoomEdit.list}
                          disabled={busy}
                          onChange={(patch) => setFraming((current) => ({ ...current, ...patch }))}
                          t={t}
                        />
                      )}

                      {panel === "export" && (
                        <OutputPanel
                          output={output}
                          keepTracks={keepTracks}
                          separateTracks={adjustable.length}
                          seconds={result.seconds}
                          disabled={busy}
                          onChange={(patch) => setOutput((current) => ({ ...current, ...patch }))}
                          onKeepTracks={setKeepTracks}
                          t={t}
                        />
                      )}
                    </div>
                  </aside>
                </LayoutPanel>

                <ResizeBar orientation="vertical" label={t("clips.editor.menu.resize")} color={accentColor.value} />

                <LayoutPanel id="main" minSize={MAIN_MIN} className="flex" style={{ overflow: "hidden" }}>
                  <main className={CARD}>
                    <div className="min-h-0 flex-1 px-4 pb-2 pt-4" onPointerDown={deselect}>
                      <div className="flex h-full w-full items-center justify-center" style={{ containerType: "size" }}>
                        <div
                          ref={frameRef}
                          className="group relative overflow-hidden rounded border border-white/10 bg-black shadow-2xl"
                          style={{
                            width: `min(100cqw, calc(100cqh * ${ratio}))`,
                            height: `min(100cqh, calc(100cqw / ${ratio}))`,
                            containerType: "size",
                          }}
                        >
                          <StageLayer
                            role="main"
                            live={live}
                            scene={scene}
                            pair={pair}
                            whole={framingZoom}
                            video={videoRef}
                            blanked={blanked}
                            overlays={overlays}
                            art={met >= 0 && sideArt("main")}
                          >
                            <video
                              ref={videoRef}
                              src={src}
                              onError={onUnplayable}
                              onTimeUpdate={onSilentVideo}
                              onSeeking={freeze.onSeeking}
                              onSeeked={freeze.onSeeked}
                              onPlay={freeze.onPlay}
                              onPlaying={freeze.onPlaying}
                              className="block h-full w-full cursor-pointer object-contain"
                              onClick={preview}
                              onLoadedMetadata={(event) => {
                                const video = event.currentTarget;
                                if (video.videoWidth > 0 && video.videoHeight > 0) {
                                  setFrame({ width: video.videoWidth, height: video.videoHeight });
                                }
                              }}
                            />
                            <SeekFreezeFrame canvasRef={freeze.canvasRef} />
                          </StageLayer>
                          <StageLayer
                            role="spare"
                            live={live}
                            scene={scene}
                            pair={pair}
                            whole={framingZoom}
                            video={standbyRef}
                            blanked={blanked}
                            overlays={overlays}
                            art={met >= 0 && sideArt("spare")}
                          >
                            <video
                              ref={standbyRef}
                              src={src}
                              muted
                              preload="auto"
                              aria-hidden="true"
                              className="pointer-events-none invisible absolute inset-0 block h-full w-full object-contain"
                            />
                          </StageLayer>

                          {buffering && (
                            <span className="pointer-events-none absolute left-1/2 top-1/2 flex h-10 w-10 -translate-x-1/2 -translate-y-1/2 items-center justify-center rounded-full bg-black/50">
                              <Icon icon="svg-spinners:ring-resize" className="h-6 w-6" style={{ color: accentColor.value }} />
                            </span>
                          )}

                          {!playing && !buffering && (
                            <span className="pointer-events-none absolute left-1/2 top-1/2 flex h-10 w-10 -translate-x-1/2 -translate-y-1/2 items-center justify-center rounded-full border border-white/10 bg-black/40 opacity-0 transition-opacity duration-150 group-hover:opacity-70">
                              <Icon icon="solar:play-bold" className="h-5 w-5 text-white" />
                            </span>
                          )}

                          {unplayable && <UnplayableVideoHint />}

                          {guide && (
                            <div
                              role="presentation"
                              title={t("clips.editor.shape.drag")}
                              onPointerDown={(event) => {
                                focusMoved.current = false;
                                if (busy) return;
                                holdPointer(event);
                                setFocusDrag({ fromX: event.clientX, fromY: event.clientY, framing, guide });
                              }}
                              onClick={() => {
                                if (!focusMoved.current) preview();
                              }}
                              className={cn("absolute border-2", busy ? "cursor-default" : "cursor-move")}
                              style={{
                                left: `${guide.left * 100}%`,
                                top: `${guide.top * 100}%`,
                                width: `${guide.width * 100}%`,
                                height: `${guide.height * 100}%`,
                                borderColor: accentColor.value,
                                boxShadow: "0 0 0 9999px rgba(0, 0, 0, 0.55)",
                              }}
                            />
                          )}

                          <ZoomLayer live={live} windowAt={windowAt} whole={framingZoom} layer={layerRef} className="pointer-events-none [&>*]:pointer-events-auto">
                            {overlays.map((overlay, index) => (
                              <OverlayBox
                                key={index}
                                overlay={overlay}
                                frame={frame}
                                picture={pictureOf(overlay)}
                                motion={motionOf(overlay)}
                                clock={stickerClock}
                                active={chosen === index}
                                clean={playing}
                                hollow={met >= 0}
                                visible={playhead >= overlay.startSeconds && playhead <= overlay.endSeconds}
                                color={accentColor.value}
                                label={t(OVERLAY_NAME[overlay.kind], { index: index + 1 })}
                                disabled={busy}
                                onPick={() => setChosen(index)}
                                onGrab={(mode, event) => grabBox(index, mode, event)}
                              />
                            ))}
                          </ZoomLayer>

                          {framingZoom && zoomEdit.picked && zoomed !== null && (
                            <ZoomGuide
                              zoom={zoomEdit.picked}
                              frameRef={frameRef}
                              color={accentColor.value}
                              disabled={busy}
                              label={t("clips.editor.shape.drag")}
                              onFocus={(focus) => zoomEdit.edit(zoomed, focus)}
                            />
                          )}

                          <JoinCover live={live} scene={scene} />

                          {(playing || scrubbing) && <FadeCover live={live} level={loudness} />}
                        </div>
                      </div>
                    </div>

                    <div className="grid shrink-0 grid-cols-[1fr_auto_1fr] items-center gap-3 px-4 pb-3 pt-1">
                      <PlayheadClock live={live} view={view} color={accentColor.value} />
                      <div className="flex items-center gap-1.5">
                        <ClipIconButton
                          icon="solar:skip-previous-bold"
                          label={t("clips.editor.transport.to_start")}
                          tooltipPosition="top"
                          onClick={() => jump(start)}
                        />
                        <ClipIconButton
                          icon="solar:rewind-back-bold"
                          label={t("clips.editor.transport.step_back")}
                          tooltipPosition="top"
                          onClick={() => step(-1)}
                        />
                        <ClipIconButton
                          icon={playing ? "solar:pause-bold" : "solar:play-bold"}
                          label={playing ? t("clips.editor.transport.pause") : t("clips.trim.preview")}
                          tooltipPosition="top"
                          onClick={preview}
                          className="mx-1 h-10 w-10 [&_svg]:h-5 [&_svg]:w-5"
                        />
                        <ClipIconButton
                          icon="solar:rewind-forward-bold"
                          label={t("clips.editor.transport.step_forward")}
                          tooltipPosition="top"
                          onClick={() => step(1)}
                        />
                        <ClipIconButton
                          icon="solar:skip-next-bold"
                          label={t("clips.editor.transport.to_end")}
                          tooltipPosition="top"
                          onClick={() => jump(end)}
                        />
                      </div>
                      <span className="min-w-0 justify-self-end truncate font-minecraft text-sm tabular-nums leading-none text-white/50">
                        {formatTime(view.length)}
                      </span>
                    </div>
                  </main>
                </LayoutPanel>

                <ResizeBar
                  orientation="vertical"
                  label={t("clips.editor.menu.resize")}
                  color={accentColor.value}
                  disabled={!inspecting}
                />

                <LayoutPanel
                  id="inspector"
                  panelRef={inspectorPanel}
                  defaultSize={INSPECTOR.default}
                  minSize={INSPECTOR.min}
                  maxSize={INSPECTOR.max}
                  collapsible
                  collapsedSize={0}
                  groupResizeBehavior="preserve-pixel-size"
                  className="flex"
                  style={{ overflow: "hidden" }}
                >
                  {zoomEdit.picked && zoomed !== null ? (
                    <ZoomInspector
                      zoom={zoomEdit.picked}
                      index={zoomed}
                      view={view}
                      accent={accentColor.value}
                      busy={busy}
                      onEdit={(patch) => zoomEdit.edit(zoomed, patch)}
                      onDrop={() => dropZoom(zoomed)}
                      t={t}
                    />
                  ) : speedEdit.picked && slowed !== null ? (
                    <SpeedInspector
                      speed={speedEdit.picked}
                      index={slowed}
                      view={view}
                      accent={accentColor.value}
                      busy={busy}
                      onEdit={(patch) => speedEdit.edit(slowed, patch)}
                      onDrop={() => dropSpeed(slowed)}
                      t={t}
                    />
                  ) : effectEdit.picked && looked !== null ? (
                    <LookInspector
                      effect={effectEdit.picked}
                      view={view}
                      accent={accentColor.value}
                      busy={busy}
                      onEdit={(patch) => effectEdit.edit(looked, patch)}
                      onDrop={() => dropLook(looked)}
                      t={t}
                    />
                  ) : joined >= 0 ? (
                    <JoinInspector
                      cut={removed[joined]}
                      index={joined}
                      longest={(kind) =>
                        longestTransition(removed, joined, kind, view, speedEdit.list, result.from, result.to)
                      }
                      view={view}
                      accent={accentColor.value}
                      busy={busy}
                      spread={joinSpread}
                      onChange={(transition: ClipTransition | null) =>
                        setTransition(removed[joined].startSeconds, transition)
                      }
                      onDrop={() => setTransition(removed[joined].startSeconds, null)}
                      t={t}
                    />
                  ) : (
                    <OverlayInspector
                      picked={picked}
                      pictureMissing={pictureOf(picked) === null}
                      chosen={chosen}
                      view={view}
                      accent={accentColor.value}
                      busy={busy}
                      editOverlay={editOverlay}
                      copyOverlay={copyOverlay}
                      spreadOverlay={spreadOverlay}
                      dropOverlay={dropOverlay}
                      t={t}
                    />
                  )}
                </LayoutPanel>
              </Group>
            </div>
          </LayoutPanel>

          <ResizeBar orientation="horizontal" label={t("clips.editor.menu.resize")} color={accentColor.value} />

          <LayoutPanel
            id="timeline"
            panelRef={timelinePanel}
            defaultSize={TIMELINE.default}
            minSize={TIMELINE.min}
            maxSize={TIMELINE.max}
            collapsible
            collapsedSize={TIMELINE.collapsed}
            groupResizeBehavior="preserve-pixel-size"
            onResize={(size) => setTimelineShown(size.inPixels > TIMELINE.collapsed)}
            className="flex flex-col"
            style={{ overflow: "hidden" }}
          >
            <section ref={timelineCard} className={CARD}>
              <div className={PANEL_HEAD}>
                <div className="flex shrink-0 items-center gap-1.5">
                  <ClipIconButton
                    icon="solar:undo-left-bold"
                    label={t("clips.editor.transport.undo")}
                    onClick={history.undo}
                    disabled={!history.canUndo}
                  />
                  <ClipIconButton
                    icon="solar:undo-right-bold"
                    label={t("clips.editor.transport.redo")}
                    onClick={history.redo}
                    disabled={!history.canRedo}
                  />
                  <span className="mx-1 h-6 w-px bg-white/10" />
                  <ClipIconButton
                    icon="solar:scissors-square-bold"
                    label={t("clips.editor.cut.start")}
                    aria-pressed={mark !== null}
                    onClick={toggleMark}
                    disabled={busy}
                    className={cn(mark && "bg-white/10")}
                    style={mark ? { color: accentColor.value, borderColor: accentColor.value } : undefined}
                  />
                </div>
                <span className="h-6 w-px shrink-0 bg-white/10" />
                <div className="flex min-w-0 items-center gap-4 overflow-hidden">
                  <Readout label={t("clips.trim.from")} value={formatTime(view.toView(shot.from))} />
                  <Readout
                    label={t("clips.trim.kept_label")}
                    value={`${shownSeconds.toFixed(1)} s`}
                    strong
                  />
                  <Readout label={t("clips.trim.to")} value={formatTime(view.toView(shot.to))} />
                </div>
                {render.rendering && (
                  <Button
                    variant="secondary"
                    size="xs"
                    className="ml-auto shrink-0"
                    onClick={render.cancel}
                    disabled={render.cancelling}
                    icon={<Icon icon="solar:close-circle-bold" className="h-4 w-4" />}
                  >
                    {render.cancelling ? t("clips.editor.export.cancelling") : t("common.cancel")}
                  </Button>
                )}
                <Button
                  variant="success"
                  size="xs"
                  className={cn("shrink-0", !render.rendering && "ml-auto")}
                  onClick={() => void save()}
                  disabled={!canSave}
                  icon={
                    <Icon
                      icon={busy ? "svg-spinners:ring-resize" : "solar:check-circle-bold"}
                      className="h-4 w-4"
                    />
                  }
                >
                  {render.rendering && exportPercent !== null ? `${exportPercent} %` : t("clips.trim.save")}
                </Button>
                <EdgeGrip
                  panel={timelinePanel}
                  label={t("clips.editor.menu.resize")}
                  color={accentColor.value}
                  onDrag={(active) => {
                    gripping.current = active;
                    if (active) timelineSized.current = true;
                  }}
                />
              </div>
              <div
                ref={timelineBody}
                className="custom-scrollbar min-h-0 min-w-0 flex-1 overflow-y-auto overflow-x-hidden"
              >
                <div ref={timelineContent} className="px-3 py-2">
                  <div className="mb-2 flex h-7 items-center gap-3">
                    {movable.length > 0 && (
                      <>
                        <TrackLink
                          separate={separate}
                          color={accentColor.value}
                          disabled={busy}
                          onChange={link}
                          t={t}
                        />
                        {separate && (
                          <p className="min-w-0 truncate font-minecraft text-xs text-white/50">
                            {t("clips.editor.link.hint")}
                          </p>
                        )}
                      </>
                    )}
                    {mark ? (
                      <div className="ml-auto flex shrink-0 items-center gap-2">
                        <span className="font-minecraft text-xs text-white/60">{t("clips.editor.cut.label")}</span>
                        <span className="font-minecraft text-sm tabular-nums" style={{ color: accentColor.value }}>
                          {`${(view.toView(mark.endSeconds) - view.toView(mark.startSeconds)).toFixed(1)} s`}
                        </span>
                        <Button
                          variant="secondary"
                          size="xs"
                          onClick={cancelMark}
                          icon={<Icon icon="solar:close-circle-bold" className="h-4 w-4" />}
                        >
                          {t("common.cancel")}
                        </Button>
                        <Button
                          variant="destructive"
                          size="xs"
                          onClick={removeMark}
                          disabled={busy}
                          icon={<Icon icon="solar:trash-bin-trash-bold" className="h-4 w-4" />}
                        >
                          {t("clips.editor.cut.apply")}
                        </Button>
                      </div>
                    ) : (
                      <p className="ml-auto min-w-0 truncate font-minecraft text-[11px] text-white/40">
                        {overlays.length > 0
                          ? t("clips.editor.overlay.hint")
                          : t("clips.editor.remove.hint")}
                      </p>
                    )}
                  </div>

                  <div ref={lanesScroll} className="no-scrollbar overflow-x-auto">
                  <div
                    className="relative flex select-none flex-col gap-1.5"
                    style={{ width: `calc(9.5rem + (100% - 9.5rem) * ${timelineZoom.zoom})` }}
                  >
                    <div className="flex">
                      <div className="w-[9.5rem] shrink-0" />
                      <Ruler
                        scale={scaleRef}
                        duration={view.length}
                        onScrub={(clientX) => {
                          scrubTo(clientX);
                          setScrubbing(true);
                        }}
                      />
                    </div>

                    {moments.length > 0 && (
                      <MarkerLane
                        moments={moments}
                        view={view}
                        from={shot.from}
                        to={shot.to}
                        color={accentColor.value}
                        onScrub={(clientX) => {
                          scrubTo(clientX);
                          setScrubbing(true);
                        }}
                        onJump={goTo}
                        t={t}
                      />
                    )}

                    <Lane
                      icon="solar:videocamera-bold"
                      name={t("clips.editor.timeline.video")}
                      tint={accentColor.value}
                      height="h-16"
                      active={separate && lane === "video"}
                      onPick={() => {
                        setLane("video");
                        deselect();
                      }}
                      onScrub={(clientX) => {
                        scrubTo(clientX);
                        setScrubbing(true);
                        setLane("video");
                        deselect();
                      }}
                    >
                      {filmstrip ? (
                        <Pieces view={view}>
                          <img
                            src={filmstrip}
                            alt=""
                            draggable={false}
                            className="pointer-events-none absolute inset-0 h-full w-full object-cover opacity-90"
                          />
                        </Pieces>
                      ) : (
                        <div className="absolute inset-0 flex items-center justify-center">
                          <Icon icon="svg-spinners:ring-resize" className="h-4 w-4 text-white/40" />
                        </div>
                      )}

                      <FadeMarks fades={fades} view={view} from={result.from} to={result.to} />
                      {laneMarks("video", blanked, unblank)}

                      {separate && (
                        <div className="pointer-events-none absolute inset-0 z-10">
                          {clipMasks(shot.from, shot.to)}
                          {clipHandles(shot.from, shot.to)}
                        </div>
                      )}
                    </Lane>

                    {drawn.map((track) => {
                      const own = laneWindow(windows[track.stream], start, end);
                      const apart = separate && (track.adjustable || lanes.length === 1);
                      return (
                        <AudioLane
                          key={track.stream}
                          track={track}
                          name={trackName(track.label, t)}
                          movable={apart}
                          volume={track.adjustable ? (volumes[track.stream] ?? 100) : 100}
                          view={view}
                          tone={accentColor.light}
                          disabled={busy}
                          clipFrom={start}
                          clipTo={end}
                          from={own.from}
                          to={own.to}
                          trimmed={own.start !== null || own.end !== null}
                          trimming={laneTrim?.stream === track.stream ? laneTrim.edge : null}
                          onChange={(volume) =>
                            setVolumes((current) => ({ ...current, [track.stream]: volume }))
                          }
                          active={separate && lane === track.stream}
                          onSelect={() => {
                            setLane(track.stream);
                            deselect();
                          }}
                          onPick={(clientX) => {
                            scrubTo(clientX);
                            setScrubbing(true);
                            setLane(track.stream);
                            deselect();
                          }}
                          marks={laneMarks(track.stream, muted[track.stream] ?? [], (index) =>
                            unmute(track.stream, index),
                          )}
                          onTrim={(edge) => setLaneTrim({ stream: track.stream, edge })}
                          onTrimNudge={(edge, by) =>
                            trimTrack(track.stream, edge, view.shift(edge === "start" ? own.from : own.to, by))
                          }
                          onTrimReset={() =>
                            setWindows((current) => ({ ...current, [track.stream]: NO_WINDOW }))
                          }
                          t={t}
                        />
                      );
                    })}

                    {song && (
                      <MusicLane
                        song={song}
                        missing={songMissing}
                        length={music.length}
                        stretch={result}
                        view={view}
                        tint={accentColor.light}
                        active={panel === "audio"}
                        disabled={busy}
                        onPick={() => {
                          setPanel("audio");
                          setChosen(null);
                        }}
                        onMute={(volume) => editSong({ volume })}
                        t={t}
                      />
                    )}

                    {overlays.map((overlay, index) => (
                      <OverlayLane
                        key={index}
                        overlay={overlay}
                        view={view}
                        active={chosen === index}
                        accent={accentColor.value}
                        name={t(OVERLAY_NAME[overlay.kind], { index: index + 1 })}
                        disabled={busy}
                        onPick={() => setChosen(index)}
                        onGrab={(mode, event) => grabBar(index, mode, event)}
                      />
                    ))}

                    {speedEdit.list.length > 0 && (
                      <StretchLane
                        icon={SPEED_ICON}
                        name={t("clips.editor.speed.lane")}
                        spans={speedEdit.list}
                        names={speedEdit.list.map((speed) => `${speed.rate}x`)}
                        chosen={slowed}
                        view={view}
                        tint={accentColor.value}
                        disabled={busy}
                        onPick={setSpeed}
                        onGrab={speedEdit.grab}
                      />
                    )}

                    {zoomEdit.list.length > 0 && (
                      <StretchLane
                        icon={ZOOM_ICON}
                        name={t("clips.editor.zoom.lane")}
                        spans={zoomEdit.list}
                        names={zoomEdit.list.map((zoom) => `${zoom.factor.toFixed(1)}x`)}
                        chosen={zoomed}
                        view={view}
                        tint={accentColor.value}
                        disabled={busy}
                        onPick={setZoom}
                        onGrab={zoomEdit.grab}
                      />
                    )}

                    {EFFECTS.map(({ kind, icon, label }) => {
                      const own = effectEdit.list.flatMap((effect, index) => (effect.kind === kind ? [index] : []));
                      if (own.length === 0) return null;
                      const at = looked === null ? -1 : own.indexOf(looked);
                      return (
                        <StretchLane
                          key={kind}
                          icon={icon}
                          name={t(label)}
                          spans={own.map((index) => effectEdit.list[index])}
                          names={own.map((index) => `${Math.round(effectEdit.list[index].strength * 100)} %`)}
                          chosen={at < 0 ? null : at}
                          view={view}
                          tint={accentColor.value}
                          disabled={busy}
                          onPick={(place) => setLook(own[place])}
                          onGrab={(place, mode, event) => effectEdit.grab(own[place], mode, event)}
                        />
                      );
                    })}

                    <div className="timeline-clip pointer-events-none absolute inset-y-0 left-[9.5rem] right-0">
                      {!separate && clipMasks(start, end)}
                      {removed.map((span, index) => (
                        <JoinMark
                          key={index}
                          span={span}
                          color={accentColor.value}
                          active={joined === index}
                          icon={TRANSITIONS.find(({ kind }) => kind === span.transition?.kind)?.icon ?? JOIN_ICON}
                          half={joins.find((join) => join.from === span.startSeconds)?.half ?? 0}
                          label={t("clips.editor.join.pick")}
                          disabled={busy}
                          view={view}
                          onPick={() => showJoin(index)}
                          onRestore={() => unremove(index)}
                          t={t}
                        />
                      ))}
                      <PlayheadMark live={live} view={view} color={accentColor.value} />

                      {!separate && clipHandles(start, end)}
                      {target === "all" && cutRange("bottom-0 top-[1.875rem]")}
                    </div>
                  </div>
                  </div>
                  <ZoomBar
                    scroller={lanesScroll}
                    track={scaleRef}
                    hidden={!timelineZoom.canZoomOut}
                    color={accentColor.value}
                  />
                </div>
              </div>
            </section>
          </LayoutPanel>
        </Group>
      </div>
    </WindowFrame>
  );
}

export function WindowButton({
  icon,
  label,
  onClick,
  danger = false,
  disabled = false,
  iconClassName = "h-4 w-4",
}: {
  icon: string;
  label: string;
  onClick: () => void;
  danger?: boolean;
  disabled?: boolean;
  iconClassName?: string;
}) {
  return (
    <button
      type="button"
      aria-label={label}
      onClick={onClick}
      disabled={disabled}
      className={cn(
        "flex h-8 w-8 items-center justify-center rounded transition-colors disabled:cursor-not-allowed disabled:opacity-40",
        danger ? "enabled:hover:bg-red-500/80" : "enabled:hover:bg-white/10",
      )}
    >
      <Icon icon={icon} className={cn(iconClassName, "text-white/70")} />
    </button>
  );
}
