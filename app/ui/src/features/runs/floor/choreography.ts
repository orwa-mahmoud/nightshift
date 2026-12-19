import { Vector3 } from "three";

/** How far apart two figures stand side by side. */
export const STANDING_GAP = 0.85;

/** Places for `count` figures side by side, centred on one, each `STANDING_GAP` from the next. */
export const sideBySide = (middle: Vector3, count: number): readonly Vector3[] =>
  Array.from({ length: count }, (_, index) => new Vector3(middle.x + (index - (count - 1) / 2) * STANDING_GAP, 0, middle.z));
