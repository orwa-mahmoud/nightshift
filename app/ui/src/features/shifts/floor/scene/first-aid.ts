import { Group } from "three";
import { MATERIALS } from "./palette";
import { at, ball, block, fuse, named, post, type Solid } from "./shapes";

/** A red cross, as those who carry somebody off wear it and what they leave with carries it. */
export const cross = (size: number): Group => {
  const group = new Group();
  return fuse(group.add(block(size, size / 3, 0.02, MATERIALS.alarm, 0.005), block(size / 3, size, 0.02, MATERIALS.alarm, 0.005)));
};

const LINEN = { roughness: 0.95 } as const;
/** Half the width and the depth of the wrap: round, and wide enough for the corners of a square head. */
const WRAP = { x: 0.3, z: 0.272 } as const;

/** One turn of linen round the head, tilted by `roll` to a side and `pitch` to the front. */
const turnOf = (y: number, roll: number, pitch: number, color: string): Solid => {
  const turn = at(post(0.97, 1, 0.05, color, LINEN), 0, y, 0);
  turn.scale.set(WRAP.x, 1, WRAP.z);
  turn.rotation.set(pitch, 0, roll);
  return turn;
};

/** What the doctor wraps a head in after a crash: linen over the crown, turned askew round the brow, a red cross before and behind, and the knot at the back. */
export const bandage = (): Group => {
  const group = named("bandage", new Group());
  const crown = at(ball(0.3, MATERIALS.linen, LINEN), 0, 0.15, 0);
  crown.scale.set(WRAP.x / 0.3, 0.5, WRAP.z / 0.3);
  const knot = at(new Group(), 0.12, 0.15, -WRAP.z * 0.9);
  knot.add(ball(0.045, MATERIALS.linen, LINEN));
  for (const side of [-1, 1]) {
    const end = at(block(0.055, 0.16, 0.025, MATERIALS.linen, 0.012, LINEN), side * 0.045, -0.075, -0.02);
    end.rotation.z = side * 0.4;
    knot.add(end);
  }
  group.add(crown, turnOf(0.15, 0.06, 0, MATERIALS.linen), turnOf(0.175, -0.1, 0, MATERIALS.linenFold), turnOf(0.2, 0.08, 0, MATERIALS.linen), knot);
  group.visible = false;
  // The crosses are drawn on their own: each is already one shape with its colours in it.
  return fuse(group).add(at(cross(0.15), -0.07, 0.2, WRAP.z), at(cross(0.15), -0.07, 0.2, -WRAP.z));
};
