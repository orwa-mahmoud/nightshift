/** A place on the floor. */
export interface Spot {
  readonly x: number;
  readonly z: number;
}

/** A part of the floor something stands on. */
export interface Box {
  readonly minX: number;
  readonly maxX: number;
  readonly minZ: number;
  readonly maxZ: number;
}

/** How far the first tube keeps from the furniture, and each next lane beside it. */
const CLEARANCE = 0.12;
const LANE_WIDTH = 0.08;
const LANES = 8;
/** What a corner costs, as a length: a tube with few corners is easy to follow. */
const CORNER = 0.8;
/** Where a cup may stand from its seat, the first free place taken. */
const CUP_PLACES: readonly Spot[] = [{ x: 0.5, z: 0 }, { x: -0.5, z: 0 }, { x: 0, z: 0.5 }, { x: 0, z: -0.5 }];
const ELBOW_ROOM = 0.4;

const within = ({ x, z }: Spot, box: Box): boolean => x > box.minX && x < box.maxX && z > box.minZ && z < box.maxZ;

const distance = ({ x, z }: Spot, box: Box): number => Math.max(box.minX - x, x - box.maxX, box.minZ - z, z - box.maxZ);

const grown = (box: Box, by: number): Box => ({ minX: box.minX - by, maxX: box.maxX + by, minZ: box.minZ - by, maxZ: box.maxZ + by });

/** Whether a straight piece along an axis goes through a box; along its edge is beside it. */
const crosses = (from: Spot, to: Spot, box: Box): boolean =>
  Math.max(from.x, to.x) > box.minX && Math.min(from.x, to.x) < box.maxX && Math.max(from.z, to.z) > box.minZ && Math.min(from.z, to.z) < box.maxZ;

/** Where the cup of a seat stands: beside it, clear of the furniture and of the other seats. */
export const cupPlace = (seat: Spot, obstacles: readonly Box[], others: readonly Spot[]): Spot => {
  const places = CUP_PLACES.map((place) => ({ x: seat.x + place.x, z: seat.z + place.z }));
  const free = places.filter((place) => !obstacles.some((box) => within(place, box)));
  return free.find((place) => others.every((other) => Math.hypot(other.x - place.x, other.z - place.z) > ELBOW_ROOM)) ?? free[0] ?? { x: seat.x, z: seat.z };
};

const ascending = (values: readonly number[]): number[] => [...new Set(values)].sort((left, right) => left - right);

interface Step {
  readonly column: number;
  readonly row: number;
  /** Whether it was reached along a row, across the room. */
  readonly across: boolean | null;
  readonly cost: number;
  readonly before: Step | null;
}

const cornersOf = (end: Step, spotOf: (step: Step) => Spot): Spot[] => {
  const corners: Spot[] = [];
  let after: Step | null = null;
  for (let step: Step | null = end; step !== null; step = step.before) {
    if (after === null || step.before === null || step.across !== after.across) corners.unshift(spotOf(step));
    after = step;
  }
  return corners;
};

/** The way with the least length and the fewest corners along the edges of the boxes; null when there is none. */
const search = (from: Spot, to: Spot, boxes: readonly Box[], bounds: Box): Spot[] | null => {
  const columns = ascending([from.x, to.x, ...boxes.flatMap((box) => [box.minX, box.maxX]).filter((x) => x >= bounds.minX && x <= bounds.maxX)]);
  const rows = ascending([from.z, to.z, ...boxes.flatMap((box) => [box.minZ, box.maxZ]).filter((z) => z >= bounds.minZ && z <= bounds.maxZ)]);
  const spotOf = ({ column, row }: Pick<Step, "column" | "row">): Spot => ({ x: columns[column] ?? from.x, z: rows[row] ?? from.z });
  const open: Step[] = [{ column: columns.indexOf(from.x), row: rows.indexOf(from.z), across: null, cost: 0, before: null }];
  const reached = new Set<string>();
  for (;;) {
    const nearest = open.reduce((best, step, index) => (step.cost < (open[best]?.cost ?? Infinity) ? index : best), 0);
    const [step] = open.splice(nearest, 1);
    if (step === undefined) return null;
    const here = spotOf(step);
    if (here.x === to.x && here.z === to.z) return cornersOf(step, spotOf);
    const key = `${String(step.column)} ${String(step.row)} ${String(step.across)}`;
    if (reached.has(key)) continue;
    reached.add(key);
    openNeighbours(step, here, columns, rows, boxes, spotOf, open);
  }
};

/** Offers the four neighbouring places of `step` as further ways. */
const openNeighbours = (step: Step, here: Spot, columns: readonly number[], rows: readonly number[], boxes: readonly Box[], spotOf: (step: Pick<Step, "column" | "row">) => Spot, open: Step[]): void => {
  for (const [right, down] of [[1, 0], [-1, 0], [0, 1], [0, -1]] as const) {
    const next = { column: step.column + right, row: step.row + down };
    if (columns[next.column] === undefined || rows[next.row] === undefined) continue;
    const there = spotOf(next);
    if (boxes.some((box) => crosses(here, there, box))) continue;
    const across = right !== 0;
    const corner = step.across !== null && step.across !== across ? CORNER : 0;
    open.push({ ...next, across, cost: step.cost + Math.abs(there.x - here.x) + Math.abs(there.z - here.z) + corner, before: step });
  }
};

/**
 * A tube's way over the floor, as its corners. It goes around the furniture, farther out for a
 * higher `lane` so tubes run side by side; nearer where a gap is narrow, and straight over only
 * where no way around is left.
 */
export const routeBetween = (from: Spot, to: Spot, obstacles: readonly Box[], bounds: Box, lane: number): readonly Spot[] => {
  const around = obstacles.filter((box) => !within(from, box) && !within(to, box));
  for (const clearance of [CLEARANCE + (lane % LANES) * LANE_WIDTH, CLEARANCE, 0]) {
    // An end beside the furniture is reached by going as near as it stands.
    const way = search(from, to, around.map((box) => grown(box, Math.max(0, Math.min(clearance, distance(from, box), distance(to, box))))), bounds);
    if (way !== null) return way;
  }
  return [from, { x: from.x, z: to.z }, to];
};
