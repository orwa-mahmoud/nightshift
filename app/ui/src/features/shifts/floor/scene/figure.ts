import { MathUtils, type Object3D, type Vector3Like } from "three";

/** How an arm hangs from its shoulder: raised about the side axis, then swung out about the front one. Straight down is 0, 0. */
export interface Swing {
  readonly raise: number;
  readonly out: number;
}

/** The upper body: the left arm, the right one, and how far it leans over. The legs stay as the figure has them. */
export interface Posture {
  readonly arms: readonly [Swing, Swing];
  readonly lean: number;
}

/** A posture of the left arm, the right one and the back. */
export const posture = (left: Swing, right: Swing, lean = 0): Posture => ({ arms: [left, right], lean });

/** How a head is held, in turns about its own neck. */
export interface Gaze {
  readonly nod: number;
  readonly turn: number;
  readonly tilt: number;
}

/** How a head is held to look along `way`, given in the frame the neck turns in, and no farther than a neck goes. */
export const gazeAlong = ({ x, y, z }: Vector3Like): Gaze => ({ nod: MathUtils.clamp(Math.atan2(-y, Math.hypot(x, z)), -0.4, 0.75), turn: MathUtils.clamp(Math.atan2(x, z), -1.1, 1.1), tilt: 0 });

/** How a character shows in what its agent does at a desk; it changes no finding, no vote and no result. */
export const EXPRESSIONS = { inspector: "inspector", cheerful: "cheerful" } as const;
export type Expression = (typeof EXPRESSIONS)[keyof typeof EXPRESSIONS];

/**
 * A figure another part of the scene directs where it sits. It eases into what it is told, or takes it
 * at once where nothing moves, and keeps it until it is told otherwise; null gives that part of it back
 * to whatever it was doing.
 */
export interface DirectedFigure {
  /** The head at its neck, facing along its z: for glasses and the like. */
  readonly head: Object3D;
  /** The left hand, then the right, each the child of its shoulder. */
  readonly hands: readonly [Object3D, Object3D];
  pose(posture: Posture | null): void;
  /** A way to hold the head, or a place in the room to look at. */
  gaze(gaze: Gaze | { readonly at: Vector3Like } | null): void;
  /** Puts something in its right hand, drawn from the grip up and kept upright however the arm is raised. Whoever made it frees it. */
  hold(prop: Object3D | null): void;
  /** Turns it on its chair, as a turn about the vertical; null turns it back. */
  turn(facing: number | null): void;
}
