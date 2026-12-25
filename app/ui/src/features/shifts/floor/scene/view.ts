/** Where the camera stands to show the floor. */
import { Vector3 } from "three";
import type { RoomSize } from "./layout";

export const FIELD_OF_VIEW = 32;
/** Where the camera looks from, as a direction from the middle of the room. */
export const VIEW = new Vector3(0.1, 0.62, 1).normalize();
/** How much of the picture the room may fill. */
const SPARE_ROOM = 0.97;

export interface Shown {
  readonly room: RoomSize;
  /** How far out from the wall the floor is shown. */
  readonly front: number;
  /** How high the highest thing at the wall is. */
  readonly tall: number;
  /** How much wider than high the picture is. */
  readonly aspect: number;
}

export interface View {
  readonly eye: Vector3;
  readonly middle: Vector3;
  readonly distance: number;
}

/** Where the camera stands, as near as still shows all of the floor from the wall to `front`, and the point it looks at. */
export const viewOf = ({ room: { width, depth, height }, front, tall, aspect }: Shown): View => {
  const half = Math.tan((FIELD_OF_VIEW * Math.PI) / 360) * SPARE_ROOM;
  const middle = new Vector3(0, height * 0.3, (front - depth / 2) / 2);
  // How far back each corner asks for, seen along the line the camera looks down.
  const [right, up] = [new Vector3(0, 1, 0).cross(VIEW).normalize(), new Vector3()];
  up.crossVectors(VIEW, right);
  const corners = [-1, 1].flatMap((side) => [new Vector3((side * width) / 2, -0.4, front), new Vector3((side * width) / 2, tall, -depth / 2)]);
  const distance = Math.max(...corners.map((corner) => {
    const from = corner.sub(middle);
    return from.dot(VIEW) + Math.max(Math.abs(from.dot(right)) / (half * aspect), Math.abs(from.dot(up)) / half);
  }));
  return { eye: middle.clone().addScaledVector(VIEW, distance), middle, distance };
};
