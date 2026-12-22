/** What a figure is doing with itself where it stands or sits. */
export const POSES = { read: "read", queue: "queue", write: "write", stamp: "stamp", stand: "stand", walk: "walk", push: "push", haul: "haul", reach: "reach", type: "type", sleep: "sleep", wait: "wait", weary: "weary", lost: "lost", slump: "slump", lie: "lie" } as const;
export type Pose = (typeof POSES)[keyof typeof POSES];

export const SEATED: ReadonlySet<Pose> = new Set([POSES.read, POSES.stamp, POSES.type, POSES.sleep, POSES.wait, POSES.weary, POSES.lost, POSES.slump]);
/** Its feet go with the ground it covers. */
export const STRIDING: ReadonlySet<Pose> = new Set([POSES.walk, POSES.push, POSES.haul]);
/** It stands or walks with its arms free, so a paper can be carried before it. */
export const FREE_ARMED: ReadonlySet<Pose> = new Set([POSES.stand, POSES.walk, POSES.push]);
/** Somebody who is unwell: its eyes are dim and it does nothing. */
const UNWELL: ReadonlySet<Pose> = new Set([POSES.slump, POSES.lie]);
export const hasEyesShut = (pose: Pose): boolean => pose === POSES.sleep || UNWELL.has(pose);

/** What a pose moves by: the clock, how long the pose has been held, the figure's own rhythm, and its step and breath. */
export interface Beat {
  readonly time: number;
  readonly held: number;
  readonly phase: number;
  readonly stride: number;
  readonly breath: number;
  /** A page being turned: up and down again as reading starts. */
  readonly flick: number;
}
type Moves = Partial<Readonly<Record<Pose, (beat: Beat) => number>>>;

/** The typing, which a weary one slows down to a stop. */
const tapping = ({ time }: Beat, speed: number, reach: number): readonly [number, number] => [-1.1 + Math.sin(time * speed) * reach, -1.1 + Math.sin(time * speed + 1.7) * reach];

/** How far each arm is raised, the left one first. */
export const ARMS: Readonly<Record<Pose, (beat: Beat) => readonly [number, number]>> = {
  read: ({ flick }) => [-1.81 + flick * 0.21, -1.91 - flick * 0.2],
  queue: () => [-1.38, -1.47],
  write: ({ time }) => [-0.31, -2.66 + 0.041 * Math.cos(time * 19)],
  stamp: ({ held }) => [-1.4, -2.38 + 1.14 * Math.sin(Math.min(1, held * 2.8) * Math.PI)],
  stand: () => [0, 0],
  walk: ({ stride }) => [stride, -stride],
  push: () => [-1.35, -1.35],
  // Straight down, each hand on a pole.
  haul: () => [0, 0],
  reach: ({ time }) => [-0.2, -2.7 + Math.sin(time * 9) * 0.2],
  type: (beat) => tapping(beat, 14, 0.16),
  wait: () => [-0.5, -0.5],
  sleep: () => [-0.35, -0.35],
  weary: (beat) => tapping(beat, 5, 0.1 * Math.max(0, 1 - beat.held)),
  // Both hands up: it does not know what happened.
  lost: () => [-2.1, -2.1],
  slump: () => [0.1, 0.1],
  lie: () => [0, 0],
};

const overAPaper = ({ time }: Beat): number => 0.34 + 0.08 * Math.sin(time * 5);
/** How far its head is bowed; level in any other pose. */
export const NOD: Moves = { write: () => -0.55, read: overAPaper, stamp: overAPaper, slump: () => 0.6, weary: () => 0.4, sleep: ({ breath }) => 0.42 + breath * 0.03, type: () => 0.1 };
/** Where its head turns; ahead in any other pose. */
export const GAZE: Moves = {
  lost: ({ time }) => Math.sin(time * 6) * 0.5,
  read: ({ time }) => Math.sin(time * 5) * 0.19,
  queue: ({ time, phase }) => Math.sin(time * 2 + phase) * 0.47,
  type: ({ time, phase }) => Math.sin(time * 0.7 + phase) * 0.18,
};
/** How far it bends over from the hips. */
export const LEAN: Moves = { slump: () => 0.42, weary: () => 0.16, push: () => 0.16, walk: () => 0.07 };
/** How far the hand that writes swings out. */
export const PEN: Moves = { write: ({ time }) => Math.sin(time * 8) * 0.091, stamp: () => 0.45 };

/** How a paper is held: its height, its distance, and how it tilts and turns. */
export interface Hold {
  readonly height: number;
  readonly away: number;
  readonly tilt: number;
  readonly turn: number;
}
export const CARRIED: Hold = { height: 0.6, away: 0.37, tilt: -0.23, turn: 0 };
export const PAPER_HELD: Partial<Readonly<Record<Pose, (beat: Beat) => Hold>>> = {
  queue: () => CARRIED,
  read: ({ time, flick }) => ({ height: 0.707 + 0.026 * flick, away: 0.43, tilt: -0.74 + 0.3 * flick, turn: 0.105 * Math.sin(time * 4) }),
  stamp: () => ({ ...CARRIED, height: 0.52, tilt: -1.52 }),
};
