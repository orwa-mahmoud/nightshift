import { Group, MathUtils, Object3D, Quaternion, Vector3 } from "three";
import { MATERIALS } from "./palette";
import { POSES } from "./poses";
import { GRIP, LYING, Robot } from "./robot";
import { at, block, capsule, fuse, named } from "./shapes";
import { Trail, turnTo } from "./trail";

/** How fast they come, and how fast they go with somebody to carry; faster where that would take longer than `most` seconds. */
const PACE = { comes: { speed: 4, most: 4 }, leaves: { speed: 2.6, most: 7 } } as const;
const TURN = 9;
/** How far apart the two walk, and the room between them and what they carry. */
const APART = 2.7;
const BED = { width: 0.62, length: 1.84, thick: 0.07 } as const;
const POLE = { radius: 0.026, past: 0.24 } as const;
/** Laying somebody on the stretcher: how many seconds it takes, and how high it is lifted on the way. */
const LIFT = { seconds: 1, high: 0.4 } as const;
/** They come in, and go out again, within this much of the way. */
const DOORSTEP = 0.8;

const PHASES = { coming: "coming", lifting: "lifting", leaving: "leaving", gone: "gone" } as const;
type Phase = (typeof PHASES)[keyof typeof PHASES];

/** A cross, as the two wear it and the stretcher's pillow carries it. */
const cross = (size: number): Group => {
  const group = new Group();
  return fuse(group.add(block(size, size / 3, 0.02, MATERIALS.alarm, 0.005), block(size / 3, size, 0.02, MATERIALS.alarm, 0.005)));
};

/** One of the two: a plain figure with a cross on its chest and its back. */
const bearer = (end: string): Robot => {
  const robot = new Robot({ id: `crew-${end}`, host: "", name: null, colour: MATERIALS.shell, subagent: false, twin: null }, null);
  for (const side of [-1, 1]) robot.group.add(at(cross(0.15), 0, side > 0 ? 0.63 : 0.5, side * 0.24));
  robot.pose(POSES.haul);
  return robot;
};

/** The stretcher, its middle between the hands that hold it, lying along z. */
const stretcher = (): Group => {
  const group = at(named("stretcher", new Group()), 0, GRIP.height, 0);
  for (const side of [-1, 1]) {
    const pole = at(capsule(POLE.radius, APART + POLE.past * 2, MATERIALS.metal), side * GRIP.apart, 0, 0);
    pole.rotation.x = Math.PI / 2;
    group.add(pole);
  }
  for (const end of [-1, 1]) group.add(at(block(GRIP.apart * 2, 0.04, 0.06, MATERIALS.metal, 0.02), 0, 0, (end * BED.length) / 2));
  return fuse(group.add(block(BED.width, BED.thick, BED.length, MATERIALS.paper, 0.03), at(block(BED.width * 0.8, 0.05, 0.32, MATERIALS.cushion, 0.025), 0, BED.thick / 2, BED.length / 2 - 0.2)));
};

/**
 * Two figures with a stretcher, who come in, take somebody who is unwell out of its seat and carry it
 * off. They are scenery: no agent of the shift, with no name, and nothing counts them or answers a click
 * on them. The three move as one along their way, the stretcher's middle on it.
 */
export class Crew {
  /** The two and the stretcher between them, lying along z. */
  readonly group = new Group();
  readonly #bearers = [bearer("ahead"), bearer("behind")] as const;
  /** Where somebody lies: on the middle of the bed, its crown on the pillow, so it leaves feet first. */
  readonly #bed = at(new Object3D(), 0, GRIP.height + BED.thick / 2, 0);
  readonly #trail: Trail;
  readonly #start: number;
  #along: number;
  #phase: Phase = PHASES.coming;
  #lifted = 0;
  #called = false;
  /** How the one they carry sat when they took it. */
  readonly #sat = { at: new Vector3(), turn: new Quaternion() };

  /** Once called they wait `late` seconds, come along `way` until the stretcher stands at its end, and leave the way they came. */
  constructor(private readonly patient: Robot, way: readonly Vector3[], private late: number) {
    this.#trail = new Trail(way);
    this.#start = Math.min(APART / 2, this.#trail.length);
    this.#along = this.#start;
    this.#bed.rotation.y = Math.PI;
    for (const [index, { group }] of this.#bearers.entries()) group.position.z = (index === 0 ? 1 : -1) * (APART / 2);
    this.group.add(...this.#bearers.map(({ group }) => group), stretcher(), this.#bed);
    this.#stand();
  }

  /** Somebody has slumped in its seat: they set off. */
  call(): void {
    this.#called = true;
  }

  /** They stand beside the seat, so whoever is in it can be lifted. */
  get here(): boolean {
    return this.#phase !== PHASES.coming;
  }

  get gone(): boolean {
    return this.#phase === PHASES.gone;
  }

  /** The longest it can take them to come, once they are called. */
  get comesWithin(): number {
    return this.late + PACE.comes.most + LIFT.seconds;
  }

  /** The longest it can take them to be gone, once they are here. */
  static readonly leavesWithin = LIFT.seconds * 2 + PACE.leaves.most;

  live(time: number, elapsed: number, pace: number): void {
    if (!this.#called || this.gone) return;
    const passed = elapsed * pace;
    if (this.late > 0) {
      this.late -= passed;
      return;
    }
    this.#go(passed);
    this.#stand();
    for (const robot of this.#bearers) {
      // They turn round between the poles, and go back the way they came.
      robot.group.rotation.y = turnTo(robot.group.rotation.y, this.#phase === PHASES.leaving ? Math.PI : 0, Math.min(1, TURN * passed));
      robot.live(time, passed);
    }
    if (this.#phase !== PHASES.coming) this.#hold();
    if (this.#phase !== PHASES.leaving || this.#along > this.#start) return;
    this.#phase = PHASES.gone;
    this.patient.presence(0);
  }

  /** Spends time on the way in, on lifting, or on the way out. */
  #go(passed: number): void {
    const { length } = this.#trail;
    const paced = ({ speed, most }: { readonly speed: number; readonly most: number }): number => Math.max(speed, (length - this.#start) / most) * passed;
    if (this.#phase === PHASES.coming) {
      this.#along = Math.min(length, this.#along + paced(PACE.comes));
      if (this.#along < length) return;
      this.#phase = PHASES.lifting;
      this.#sat.at.copy(this.patient.group.position);
      this.#sat.turn.copy(this.patient.group.quaternion);
    } else if (this.#phase === PHASES.lifting) {
      this.#lifted = Math.min(1, this.#lifted + passed / LIFT.seconds);
      if (this.#lifted === 1) this.#phase = PHASES.leaving;
    } else this.#along = Math.max(this.#start, this.#along - paced(PACE.leaves));
  }

  /** How much of them is in the room: they come in and go out over the doorstep. */
  get #presence(): number {
    return MathUtils.smoothstep(this.#along - this.#start, 0, DOORSTEP);
  }

  /** Puts them where they are on their way. */
  #stand(): void {
    this.group.position.copy(this.#trail.at(this.#along));
    this.group.rotation.y = this.#trail.facing(this.#along);
    this.group.scale.setScalar(Math.max(this.#presence, Number.EPSILON));
    this.group.visible = this.#presence > 0;
  }

  /** Lays the one they carry on the bed, as far as it is lifted from its seat, and keeps it there: its place is the bed's own, whichever way that goes. */
  #hold(): void {
    this.#bed.updateWorldMatrix(true, false);
    const [place, turn] = [new Vector3(), new Quaternion()];
    this.#bed.matrixWorld.clone().multiply(LYING).decompose(place, turn, new Vector3());
    const share = MathUtils.smoothstep(this.#lifted, 0, 1);
    this.patient.group.position.lerpVectors(this.#sat.at, place, share).y += Math.sin(share * Math.PI) * LIFT.high;
    this.patient.group.quaternion.slerpQuaternions(this.#sat.turn, turn, share);
    if (this.#phase === PHASES.leaving) this.patient.presence(Math.max(this.#presence, Number.EPSILON));
  }
}
