import { useCallback, useEffect, useRef, useState, type RefObject } from "react";

import type { Span } from "../../services/clip-service";
import { logWarn } from "../../utils/logging-utils";
import {
  joinLoudness,
  leadStart,
  meetingAt,
  needsBoth,
  partnerRate,
  partnerTime,
  edgeOf,
  type Join,
  type Meeting,
} from "./editor/joins";
import type { TimeView } from "./editor/shared";
import type { Pair } from "./editor/stage";

const END_SLACK = 1 / 60;
const LOOKAHEAD_SECONDS = 2.5;
const HANDOVER_LEAD_SECONDS = 0.3;
const PRIMED_SLACK_SECONDS = 0.05;
const PARTNER_SLACK_SECONDS = 0.15;
const PARTNER_HEAD_START_SECONDS = 0.05;

interface Options {
  video: RefObject<HTMLVideoElement | null>;
  standby: RefObject<HTMLVideoElement | null>;
  start: number;
  end: number;
  removed: Span[];
  quiet: Span[];
  ownsSound: boolean;
  loudness: (seconds: number) => number;
  rate: (seconds: number) => number;
  joins: Join[];
  view: TimeView;
  pair: RefObject<Pair>;
  onTime: (seconds: number) => void;
}

interface Cover {
  resumeAt: number;
  from: number;
  tail: Join | null;
}

function within(spans: Span[], seconds: number): Span | undefined {
  return spans.find((span) => seconds >= span.startSeconds && seconds < span.endSeconds);
}

function upcoming(spans: Span[], seconds: number): Span | undefined {
  return spans
    .filter((span) => span.startSeconds >= seconds && span.startSeconds - seconds <= LOOKAHEAD_SECONDS)
    .sort((a, b) => a.startSeconds - b.startSeconds)[0];
}

function refuse(error: unknown) {
  logWarn(`[ClipPreview] play() was refused: ${error instanceof Error ? `${error.name}: ${error.message}` : String(error)}`);
}

export function usePlayback({
  video,
  standby,
  start,
  end,
  removed,
  quiet,
  ownsSound,
  loudness,
  rate,
  joins,
  view,
  pair,
  onTime,
}: Options) {
  const [playing, setPlaying] = useState(false);
  const [buffering, setBuffering] = useState(false);
  const latest = useRef({ end, removed, quiet, ownsSound, loudness, rate, joins, view, onTime });
  latest.current = { end, removed, quiet, ownsSound, loudness, rate, joins, view, onTime };
  const cover = useRef<Cover | null>(null);
  const uncover = useRef<(resume: boolean) => void>(() => {});
  const accompany = useRef<() => void>(() => {});

  useEffect(() => {
    const element = video.current;
    if (!element) return;
    const spare = standby.current;
    let frame = 0;

    const silent = (at: number) => !latest.current.ownsSound || within(latest.current.quiet, at) !== undefined;

    const joinOf = (hole: Span) =>
      latest.current.joins.find((join) => join.from === hole.startSeconds && needsBoth(join.kind)) ?? null;

    const aim = (hole: Span) => {
      const join = joinOf(hole);
      return join ? leadStart(join) : hole.endSeconds;
    };

    const ready = (at: number) =>
      !!spare && !spare.seeking && Math.abs(spare.currentTime - at) <= PRIMED_SLACK_SECONDS;

    const cast = (spare: Pair["spare"]) => {
      if (pair.current) pair.current.spare = spare;
    };
    const beside = () => pair.current?.spare === "beside";

    let aimed = -1;
    let early: Join | null = null;
    let waitingAt: number | null = null;

    const swell = (meeting: Meeting | null) =>
      meeting ? joinLoudness(meeting.join.kind, meeting.side, meeting.along) : 1;

    const pace = (media: HTMLVideoElement, at: number) => {
      const rate = latest.current.rate(at);
      if (media.playbackRate !== rate) media.playbackRate = rate;
    };

    const hide = () => {
      cover.current = null;
      aimed = -1;
      early = null;
      cast("off");
      if (!spare) return;
      spare.pause();
      spare.muted = true;
      spare.style.opacity = "0";
    };
    uncover.current = (resume) => {
      if (!cover.current || !spare) return;
      const at = Math.max(spare.currentTime, cover.current.from);
      hide();
      if (!resume) element.pause();
      element.currentTime = at;
      if (resume) void element.play().catch(refuse);
      else setPlaying(false);
    };

    const keepCompany = (meeting: Meeting) => {
      if (!spare) return;
      const paused = element.paused;
      const target = partnerTime(meeting);
      const apart = Math.abs(spare.currentTime - target);
      if (beside() && !paused && apart > 4 * PARTNER_SLACK_SECONDS) hide();
      if (paused ? aimed !== target : !beside() && apart > PARTNER_SLACK_SECONDS) {
        if (spare.seeking || (!paused && aimed > target)) return;
        aimed = paused ? target : target + PARTNER_SLACK_SECONDS;
        spare.currentTime = aimed;
        return;
      }
      if (spare.seeking || spare.readyState < 2) return;
      if (!beside()) cast("beside");
      spare.style.opacity = "1";
      if (paused) {
        spare.pause();
        return;
      }
      const other = meeting.side === "before" ? "after" : "before";
      spare.muted = silent(edgeOf(meeting.join, other));
      spare.volume = latest.current.loudness(element.currentTime) * joinLoudness(meeting.join.kind, other, meeting.along);
      const wanted = partnerRate(meeting);
      if (spare.playbackRate !== wanted) spare.playbackRate = wanted;
      if (spare.paused) void spare.play().catch(refuse);
    };

    const meetingOf = (at: number) => meetingAt(latest.current.joins, latest.current.view, at);

    accompany.current = () => {
      if (!element.paused || cover.current) return;
      const meeting = meetingOf(element.currentTime);
      const before = pair.current?.spare;
      if (meeting && needsBoth(meeting.join.kind)) keepCompany(meeting);
      else if (beside()) hide();
      if (beside() || before !== pair.current?.spare) latest.current.onTime(element.currentTime);
    };

    const handOver = (hole: Span) => {
      if (!spare || !ready(hole.endSeconds) || spare.readyState < 2) return false;
      const { end, removed } = latest.current;
      const after = upcoming(removed, hole.endSeconds)?.startSeconds ?? end;
      const resumeAt = Math.min(hole.endSeconds + HANDOVER_LEAD_SECONDS, end, after);
      if (resumeAt <= hole.endSeconds) return false;
      cover.current = { resumeAt, from: hole.endSeconds, tail: null };
      cast("leading");
      spare.muted = silent(hole.endSeconds);
      spare.style.opacity = "1";
      pace(spare, hole.endSeconds);
      void spare.play().catch(refuse);
      element.pause();
      element.currentTime = resumeAt;
      return true;
    };

    const takeOver = (join: Join) => {
      const { end, removed } = latest.current;
      const after = upcoming(removed, join.to)?.startSeconds ?? end;
      cover.current = {
        resumeAt: Math.max(join.closes, Math.min(join.closes + HANDOVER_LEAD_SECONDS, end, after)),
        from: join.to,
        tail: join,
      };
      cast("leading");
    };

    const settleBuffering = () => {
      if (waitingAt === null || element.currentTime === waitingAt) return;
      waitingAt = null;
      setBuffering(false);
    };

    const tick = () => {
      settleBuffering();
      const { end, removed, ownsSound, onTime } = latest.current;
      const covering = cover.current;

      if (covering && spare) {
        const now = Math.max(spare.currentTime, covering.from);
        const meeting = meetingOf(now);
        const { tail } = covering;
        spare.muted = silent(now);
        spare.volume = latest.current.loudness(now) * swell(meeting);
        pace(spare, now);
        if (tail && now < tail.closes && now < end) {
          if (ownsSound) {
            element.muted = silent(edgeOf(tail, "before"));
            element.volume = latest.current.loudness(now) * joinLoudness(tail.kind, "before", meeting?.along ?? 1);
          }
        } else if (tail) {
          covering.tail = null;
          element.pause();
          element.currentTime = covering.resumeAt;
        } else {
          pace(element, covering.resumeAt);
        }
        onTime(now);
        if (!covering.tail && now >= covering.resumeAt && !element.seeking && element.readyState >= 2) {
          void element.play().catch(refuse);
          hide();
        }
        frame = requestAnimationFrame(tick);
        return;
      }

      let now = element.currentTime;
      const hole = within(removed, now);
      const meeting = hole ? null : meetingOf(now);
      const paired = meeting !== null && needsBoth(meeting.join.kind);
      if (meeting && paired) keepCompany(meeting);
      else if (beside() && !hole && !(early && now < early.opens)) hide();
      if (spare && !paired && !beside() && !spare.seeking) {
        const next = hole ?? upcoming(removed, now);
        const join = next && !hole ? joinOf(next) : null;
        const at = next && (hole ? hole.endSeconds : aim(next));
        if (join && ready(leadStart(join)) && now >= join.opens - PARTNER_HEAD_START_SECONDS) {
          spare.playbackRate = join.rateAfter;
          early = join;
          cast("beside");
          void spare.play().catch(refuse);
        } else if (at !== null && at !== undefined && !ready(at)) {
          spare.currentTime = at;
        }
      }

      if (hole) {
        const join = joinOf(hole);
        if (join && spare && beside() && !spare.paused) {
          takeOver(join);
          onTime(join.to);
          frame = requestAnimationFrame(tick);
          return;
        }
        if (beside()) hide();
        if (handOver(hole)) {
          onTime(hole.endSeconds);
          frame = requestAnimationFrame(tick);
          return;
        }
        element.currentTime = hole.endSeconds;
        now = hole.endSeconds;
      }
      if (ownsSound) {
        element.muted = silent(now);
        element.volume = latest.current.loudness(now) * swell(meeting);
      }
      pace(element, now);
      if (now >= end) {
        element.pause();
        element.currentTime = end;
        now = end;
      }
      onTime(now);
      if (!element.paused) frame = requestAnimationFrame(tick);
    };

    const onPlay = () => {
      pace(element, cover.current?.resumeAt ?? element.currentTime);
      setPlaying(true);
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(tick);
    };
    const onPause = () => {
      if (cover.current) return;
      setPlaying(false);
      setBuffering(false);
      cancelAnimationFrame(frame);
      latest.current.onTime(element.currentTime);
      accompany.current();
    };
    const onSeeked = () => {
      if (!element.paused || cover.current) return;
      latest.current.onTime(element.currentTime);
      accompany.current();
    };
    const onPartner = () => accompany.current();
    const onWaiting = () => {
      if (cover.current) return;
      waitingAt = element.currentTime;
      setBuffering(true);
    };
    const onReady = () => {
      waitingAt = null;
      setBuffering(false);
    };

    element.addEventListener("play", onPlay);
    element.addEventListener("pause", onPause);
    element.addEventListener("seeked", onSeeked);
    element.addEventListener("waiting", onWaiting);
    element.addEventListener("playing", onReady);
    element.addEventListener("canplay", onReady);
    spare?.addEventListener("seeked", onPartner);
    spare?.addEventListener("loadeddata", onPartner);
    if (!element.paused) onPlay();

    return () => {
      cancelAnimationFrame(frame);
      hide();
      uncover.current = () => {};
      accompany.current = () => {};
      element.removeEventListener("play", onPlay);
      element.removeEventListener("pause", onPause);
      element.removeEventListener("seeked", onSeeked);
      element.removeEventListener("waiting", onWaiting);
      element.removeEventListener("playing", onReady);
      element.removeEventListener("canplay", onReady);
      spare?.removeEventListener("seeked", onPartner);
      spare?.removeEventListener("loadeddata", onPartner);
    };
  }, [pair, standby, video]);

  useEffect(() => accompany.current(), [joins, view]);

  const toggle = useCallback(() => {
    const element = video.current;
    if (!element) return;
    if (cover.current) {
      uncover.current(false);
      return;
    }
    if (!element.paused) {
      element.pause();
      return;
    }
    if (element.currentTime < start || element.currentTime >= end - END_SLACK) {
      element.currentTime = start;
    }
    void element.play().catch(refuse);
  }, [end, start, video]);

  const settle = useCallback(() => uncover.current(true), []);

  return { playing, buffering, toggle, settle };
}
