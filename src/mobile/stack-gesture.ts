const EDGE_PX = 28;
const CLOSE_SHARE = 1 / 3;
const FLICK = 0.5;

export const startsEdgeSwipe = (x: number) => x <= EDGE_PX;

export const closesOnRelease = (pulled: number, velocity: number, width: number) =>
  velocity < -FLICK ? false : velocity > FLICK || pulled > width * CLOSE_SHARE;
