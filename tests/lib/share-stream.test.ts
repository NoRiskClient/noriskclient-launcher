import { test } from "node:test";
import assert from "node:assert/strict";
import { openShareStream, type ShareSignal, type StreamPhase } from "../../src/lib/share-stream.ts";

class FakePeer {
  static all: FakePeer[] = [];
  connectionState = "new";
  localDescription = { sdp: "offer" };
  isClosed = false;
  sent: string[] = [];
  channel = { readyState: "connecting", onopen: () => {}, send: (text: string) => this.sent.push(text) };
  constructor() {
    FakePeer.all.push(this);
  }
  createDataChannel = () => this.channel;
  addTransceiver = () => ({});
  createOffer = async () => ({});
  setLocalDescription = async () => {};
  setRemoteDescription = async () => {};
  close = () => {
    this.isClosed = true;
  };
  openChannel() {
    this.channel.readyState = "open";
    this.channel.onopen();
  }
}

Object.assign(globalThis, { RTCPeerConnection: FakePeer, RTCRtpReceiver: {} });

const settled = () => new Promise((resolve) => setImmediate(resolve));

function setup(watch: ShareSignal["watch"]) {
  FakePeer.all = [];
  const unwatched: string[] = [];
  const phases: StreamPhase[] = [];
  let tellEnded = (_watch: string, _reason: string) => {};
  const signal: ShareSignal = {
    watch,
    unwatch: (id) => unwatched.push(id),
    onEnded: (listener) => {
      tellEnded = listener;
      return () => {};
    },
  };
  const stream = openShareStream("sharer", signal, { onPhase: (phase) => phases.push(phase), onMedia: () => {} });
  return { stream, unwatched, phases, ended: (id: string, reason: string) => tellEnded(id, reason) };
}

test("closing before the answer arrives still gives the watch back", async () => {
  let answer = (_: { watch: string; answer: string }) => {};
  const { stream, unwatched } = setup(() => new Promise((resolve) => (answer = resolve)));
  await settled();
  stream.close();
  answer({ watch: "w1", answer: "sdp" });
  await settled();
  assert.deepEqual(unwatched, ["w1"]);
  assert.ok(FakePeer.all.every((peer) => peer.isClosed));
});

test("an ended stream closes and is not watched again", async () => {
  const { phases, ended } = setup(async () => ({ watch: "w1", answer: "sdp" }));
  await settled();
  ended("other", "ended");
  assert.equal(phases.at(-1), "connecting");
  ended("w1", "ended");
  assert.equal(phases.at(-1), "ended");
  assert.equal(FakePeer.all.length, 1);
  assert.ok(FakePeer.all[0].isClosed);
});

test("a new connection asks for the layer that was wanted last", async () => {
  const { stream } = setup(async () => ({ watch: "w1", answer: "sdp" }));
  await settled();
  FakePeer.all[0].openChannel();
  stream.setLayer("high");
  stream.retry();
  await settled();
  FakePeer.all[1].openChannel();
  assert.deepEqual(FakePeer.all.map((peer) => peer.sent), [["low", "high"], ["high"]]);
  stream.close();
});

test("a system without WebRTC is told so right away", async () => {
  Object.assign(globalThis, { RTCPeerConnection: undefined });
  try {
    const { phases } = setup(async () => ({ watch: "w1", answer: "sdp" }));
    await settled();
    assert.deepEqual(phases, ["connecting", "unsupported"]);
  } finally {
    Object.assign(globalThis, { RTCPeerConnection: FakePeer });
  }
});

test("a connection that cannot be set up is closed and tried again", async () => {
  class BrokenPeer extends FakePeer {
    addTransceiver = () => {
      throw new Error("no video");
    };
  }
  Object.assign(globalThis, { RTCPeerConnection: BrokenPeer });
  try {
    const { stream, phases } = setup(async () => ({ watch: "w1", answer: "sdp" }));
    await settled();
    assert.equal(phases.at(-1), "lost");
    assert.ok(FakePeer.all[0].isClosed);
    stream.close();
  } finally {
    Object.assign(globalThis, { RTCPeerConnection: FakePeer });
  }
});
