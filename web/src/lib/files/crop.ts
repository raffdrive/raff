/** What stays of a picture: the places of its four edges, from 0 to 1. */
export interface Crop {
  left: number;
  top: number;
  right: number;
  bottom: number;
}

export const ALL: Crop = { left: 0, top: 0, right: 1, bottom: 1 };
/** Smaller than this, nobody can hold it any more. */
const LEAST = 0.04;

/** The edges that move with a handle: "nw" is a corner, "e" an edge, and nothing is all of it. */
export type Handle = "" | "n" | "e" | "s" | "w" | "nw" | "ne" | "se" | "sw";

const between = (least: number, value: number, most: number) =>
  Math.min(most, Math.max(least, value));

/** A handle moves so far. It never leaves the picture, and the edges never pass each other. */
export function pull(crop: Crop, handle: Handle, x: number, y: number): Crop {
  const { left, top, right, bottom } = crop;
  if (!handle) {
    const [across, down] = [between(-left, x, 1 - right), between(-top, y, 1 - bottom)];
    return { left: left + across, top: top + down, right: right + across, bottom: bottom + down };
  }
  const has = (edge: string) => handle.includes(edge);
  return {
    left: has("w") ? between(0, left + x, right - LEAST) : left,
    top: has("n") ? between(0, top + y, bottom - LEAST) : top,
    right: has("e") ? between(left + LEAST, right + x, 1) : right,
    bottom: has("s") ? between(top + LEAST, bottom + y, 1) : bottom,
  };
}

/** The same part, after the picture was turned a quarter to the right. */
export const turned = ({ left, top, right, bottom }: Crop): Crop => ({
  left: 1 - bottom,
  top: left,
  right: 1 - top,
  bottom: right,
});

/** The same part, after left and right changed places. */
export const mirrored = ({ left, right, ...rest }: Crop): Crop => ({
  ...rest,
  left: 1 - right,
  right: 1 - left,
});
