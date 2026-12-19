import type { Object3D, Vector3Like } from "three";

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

/** How a head is held, in turns about its own neck. */
export interface Gaze {
  readonly nod: number;
  readonly turn: number;
  readonly tilt: number;
}

/**
 * A figure another part of the scene directs where it sits. What it is told is shown at once and kept
 * until it is told otherwise; null gives that part of it back to whatever it was doing.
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
}
