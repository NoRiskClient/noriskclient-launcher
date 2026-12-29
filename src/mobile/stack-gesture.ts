const EDGE_PX = 28;
const CLOSE_SHARE = 1 / 3;
const FLICK = 0.5;
const TAP_SLOP_PX = 8;

export const startsEdgeSwipe = (x: number) => x <= EDGE_PX;

export const isSwipe = (fromX: number, x: number) => x - fromX > TAP_SLOP_PX;

export const closesOnRelease = (pulled: number, velocity: number, width: number) =>
  velocity < -FLICK ? false : velocity > FLICK || pulled > width * CLOSE_SHARE;
