import { type PerspectiveCamera, Vector3 } from "three";
import type { Nameplate } from "./nameplate";

/** How high the row with a name is on screen, in pixels, and how far a plate shrinks and grows to keep to it. */
const READABLE = { row: 18, least: 0.5, most: 1.6 } as const;
/** The room kept free between two plates, in pixels. */
const APART = 3;
const HARDLY = 0.5;
/** Going down costs more than going up, as a plate then comes nearer to whoever it names, and is only for a small step. */
const DOWN = { costs: 3, most: 0.4 } as const;
/** The least of its height a plate is still raised by, seen from right above. */
const STEEPEST = 0.3;
/** How much of the way a plate moves in a second to where it has room. */
const EASE = 8;

/** A plate where it is seen, in pixels. */
interface Seen {
  readonly plate: Nameplate;
  readonly depth: number;
  readonly left: number;
  readonly right: number;
  readonly low: number;
  readonly tall: number;
}

const meets = (one: Seen, other: Seen): boolean => one.left < other.right + APART && other.left < one.right + APART && one.low < other.low + other.tall + APART && other.low < one.low + one.tall + APART;

/** The nearest height at which a plate meets none of those placed. */
const freeHeight = (each: Seen, placed: readonly Seen[]): number => {
  const near = placed.filter((other) => meets({ ...each, low: other.low }, other));
  const heights = [each.low, ...near.flatMap((other) => [other.low + other.tall + APART + HARDLY, other.low - each.tall - APART - HARDLY])];
  const cost = (low: number): number => (low < each.low ? (each.low - low) * DOWN.costs : low - each.low);
  const free = heights.filter((low) => each.low - low <= each.tall * DOWN.most && !near.some((other) => meets({ ...each, low }, other)));
  return free.reduce((best, low) => (cost(low) < cost(best) ? low : best), free[0] ?? each.low);
};

/**
 * Keeps every name readable: each plate as large as the distance asks for, and none over another. The
 * nearer one keeps its place; one behind it moves to where it is free. `share` is how far they go toward
 * that at once.
 */
export const arrange = (plates: readonly Nameplate[], camera: PerspectiveCamera, height: number, passed: number | null): void => {
  camera.updateMatrixWorld();
  const share = passed === null ? 1 : Math.min(1, EASE * passed);
  const focal = height / 2 / Math.tan((camera.fov * Math.PI) / 360);
  const place = new Vector3();
  const seen = plates.filter(({ shown }) => shown).map((plate): Seen => {
    plate.anchor(place).applyMatrix4(camera.matrixWorldInverse);
    const depth = Math.max(camera.near, -place.z);
    const pixels = focal / depth;
    plate.size(Math.min(READABLE.most, Math.max(READABLE.least, READABLE.row / (plate.row * pixels))));
    const [across, tall] = [place.x * pixels, plate.height * pixels];
    return { plate, depth, left: across - (plate.width * pixels) / 2, right: across + (plate.width * pixels) / 2, low: place.y * pixels - (plate.hangs ? tall : 0), tall };
  });
  // Straight up in the room is seen the shorter, the steeper the camera looks down.
  const upright = Math.max(STEEPEST, camera.matrixWorld.elements[5]);
  const placed: Seen[] = [];
  for (const each of seen.toSorted((one, other) => one.depth - other.depth)) {
    const low = freeHeight(each, placed);
    placed.push({ ...each, low });
    each.plate.raise(((low - each.low) * each.depth) / focal / upright, share);
  }
};
