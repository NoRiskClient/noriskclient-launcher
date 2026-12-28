export type StreamPhase = "connecting" | "live" | "lost" | "failed" | "unsupported" | "ended";
export type ShareLayer = "high" | "low";

export interface ShareSignal {
  watch: (sharer: string, offer: string) => Promise<{ watch: string; answer: string }>;
  unwatch: (watch: string) => void;
  onEnded: (listener: (watch: string, reason: string) => void) => () => void;
}

export interface ShareStreamEvents {
  onPhase: (phase: StreamPhase) => void;
  onMedia: (media: MediaStream) => void;
}

export interface ShareStream {
  setLayer: (layer: ShareLayer) => void;
  retry: () => void;
  close: () => void;
}

interface Session {
  pc: RTCPeerConnection;
  channel: RTCDataChannel | null;
  watch: string | null;
  isOver: boolean;
  timer?: ReturnType<typeof setTimeout>;
}

const ENDED = "ended";
const LAYER_CHANNEL = "layers";
const CONNECT_TIMEOUT_MS = 10_000;
const DISCONNECT_GRACE_MS = 4_000;
const RETRY_MS = 2_000;
const MAX_ATTEMPTS = 4;

function preferH264(transceiver: RTCRtpTransceiver) {
  const codecs = RTCRtpReceiver.getCapabilities?.("video")?.codecs ?? [];
  const h264 = codecs.filter((codec) => codec.mimeType.toLowerCase() === "video/h264");
  if (h264.length > 0) transceiver.setCodecPreferences?.(h264);
}

export function openShareStream(sharer: string, signal: ShareSignal, { onPhase, onMedia }: ShareStreamEvents): ShareStream {
  let layer: ShareLayer = "low";
  let session: Session | null = null;
  let retryTimer: ReturnType<typeof setTimeout> | undefined;
  let attempts = 0;

  const askLayer = () => {
    if (session?.channel?.readyState === "open") session.channel.send(layer);
  };

  const hangUp = () => {
    clearTimeout(retryTimer);
    const old = session;
    session = null;
    if (!old) return;
    old.isOver = true;
    clearTimeout(old.timer);
    old.pc.close();
    if (old.watch) signal.unwatch(old.watch);
  };

  const reconnect = () => {
    hangUp();
    if (attempts >= MAX_ATTEMPTS) return onPhase("failed");
    onPhase("lost");
    retryTimer = setTimeout(connect, RETRY_MS);
  };

  const watchdog = (current: Session, ms: number) => {
    clearTimeout(current.timer);
    current.timer = setTimeout(reconnect, ms);
  };

  const showMedia = (current: Session, track: MediaStreamTrack) => {
    onMedia(new MediaStream([track]));
    track.onunmute = () => {
      if (current.isOver) return;
      clearTimeout(current.timer);
      attempts = 0;
      onPhase("live");
    };
  };

  const followConnection = (current: Session) => {
    if (current.isOver) return;
    const state = current.pc.connectionState;
    if (state === "failed") return reconnect();
    if (state === "disconnected") {
      onPhase("lost");
      watchdog(current, DISCONNECT_GRACE_MS);
    }
    if (state === "connected" && attempts === 0) {
      clearTimeout(current.timer);
      onPhase("live");
    }
  };

  const connect = async () => {
    if (typeof RTCPeerConnection === "undefined") return onPhase("unsupported");
    attempts += 1;
    let opened: Session | null = null;
    try {
      const pc = new RTCPeerConnection();
      const current: Session = { pc, channel: null, watch: null, isOver: false };
      opened = session = current;
      watchdog(current, CONNECT_TIMEOUT_MS);
      current.channel = pc.createDataChannel(LAYER_CHANNEL);
      current.channel.onopen = askLayer;
      pc.ontrack = ({ track }) => showMedia(current, track);
      pc.onconnectionstatechange = () => followConnection(current);
      preferH264(pc.addTransceiver("video", { direction: "recvonly" }));
      await pc.setLocalDescription(await pc.createOffer());
      const { watch, answer } = await signal.watch(sharer, pc.localDescription!.sdp);
      if (current.isOver) return signal.unwatch(watch);
      current.watch = watch;
      await pc.setRemoteDescription({ type: "answer", sdp: answer });
    } catch (e) {
      if (opened?.isOver) return;
      if ((e as { message?: string } | null)?.message === ENDED) end();
      else reconnect();
    }
  };

  const end = () => {
    hangUp();
    onPhase("ended");
  };

  const offEnded = signal.onEnded((watch, reason) => {
    if (session?.watch !== watch) return;
    if (reason === ENDED) end();
    else reconnect();
  });

  onPhase("connecting");
  void connect();

  return {
    setLayer: (next) => {
      if (next === layer) return;
      layer = next;
      askLayer();
    },
    retry: () => {
      hangUp();
      attempts = 0;
      onPhase("connecting");
      void connect();
    },
    close: () => {
      offEnded();
      hangUp();
    },
  };
}
