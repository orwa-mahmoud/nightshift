import { Vector3 } from "three";
import type { Desk } from "./desk";
import { type Pose, POSES } from "./poses";
import type { Robot } from "./robot";
import { turnTo } from "./trail";

/** How fast anything goes across the floor, in units a second. */
export const PACE = 4.4;
const TURN = 12;
const ARRIVED = 0.05;
/** How many seconds sitting down takes, and how fast somebody gets up off its seat. */
const SITTING = 0.35;
const RISING = 2.4;
/** How far ahead of it a figure pushes its desk. */
const AHEAD = 1.05;
/** With more than this left to do, a figure hurries, and the more the faster. */
const UNHURRIED = 6;

/** A place to be, and which way to face and what to do there. */
export interface Spot {
  readonly at: Vector3;
  readonly facing: number;
  readonly pose: Pose;
  /** Whether it holds a paper there. */
  readonly holds: boolean;
}

/** Waiting on somebody else: what to do meanwhile, what it waits for, and the longest it waits. */
export interface Wait {
  readonly pose: Pose;
  readonly facing?: number | null;
  readonly until: () => boolean;
  readonly longest: number;
  /** Happens when the wait is over; `came` is false when it ran out instead. */
  readonly done?: (came: boolean) => void;
}

type Step =
  | { readonly kind: "walk"; readonly to: Vector3; readonly desk: Desk | null }
  | { readonly kind: "act"; readonly pose: Pose; readonly facing: number | null; readonly seconds: number; readonly done: () => void }
  | { readonly kind: "wait"; readonly wait: Wait }
  | { readonly kind: "settle"; readonly spot: Spot };

/** What one figure has to do, one thing after another: walk, push its desk, take a paper, tick a box, sit down. */
export class Errands {
  readonly #steps: Step[] = [];
  #spent = 0;
  /** Where it began to sit down from. */
  readonly #from = new Vector3();

  constructor(readonly robot: Robot) {}

  get busy(): boolean {
    return this.#steps.length > 0;
  }

  /** Walks through each point in turn, pushing the desk ahead when one is given. */
  walk(points: readonly Vector3[], desk: Desk | null = null): this {
    for (const to of points) this.#steps.push({ kind: "walk", to, desk });
    return this;
  }

  /** Does something for a while, then `done` happens. */
  act(pose: Pose, seconds: number, done: () => void, facing: number | null = null): this {
    this.#steps.push({ kind: "act", pose, seconds, done, facing });
    return this;
  }

  /** Does something until `until` holds, or for `longest` at most, so a figure that never comes holds nobody up for good. */
  wait(wait: Wait): this {
    this.#steps.push({ kind: "wait", wait });
    return this;
  }

  settle(spot: Spot): this {
    this.#steps.push({ kind: "settle", spot });
    return this;
  }

  /** Drops everything and is at its place at once. */
  jump({ at, facing, holds, pose }: Spot): void {
    this.#steps.length = 0;
    this.#spent = 0;
    this.robot.presence(1);
    this.robot.group.position.copy(at);
    this.robot.group.rotation.set(0, facing, 0, "XYZ");
    this.robot.carry(holds);
    this.robot.pose(pose, true);
  }

  /** Lets itself down on its seat and turns to what it does there; whoever sits there already only takes the pose. */
  #sitDown({ at, facing, holds, pose }: Spot, time: number): number {
    const { group } = this.robot;
    if (this.#spent === 0) {
      this.#from.copy(group.position);
      this.robot.carry(holds);
      this.robot.pose(pose);
    }
    const lasts = this.#from.distanceTo(at) < ARRIVED ? 0 : SITTING;
    this.#spent += time;
    const share = lasts === 0 ? 1 : Math.min(1, this.#spent / lasts);
    group.position.lerpVectors(this.#from, at, share * (2 - share));
    group.rotation.y = share === 1 ? facing : turnTo(group.rotation.y, facing, Math.min(1, TURN * time));
    return share === 1 ? Math.max(this.#spent - lasts, Number.EPSILON) : 0;
  }

  #face(facing: number | null | undefined, time: number): void {
    const { group } = this.robot;
    if (facing !== null && facing !== undefined) group.rotation.y = turnTo(group.rotation.y, facing, Math.min(1, TURN * time));
  }

  /** Spends a frame on what it has to do. It walks faster the more it has left, but every beat it stops for lasts as long as it should, so it can be seen. */
  live(passed: number, pace: number): void {
    let left = passed * pace;
    const hurry = Math.max(1, this.#steps.length / UNHURRIED);
    while (left > 0) {
      const [step] = this.#steps;
      if (step === undefined) return;
      left = this.#do(step, left, hurry);
      if (left > 0) {
        this.#steps.shift();
        this.#spent = 0;
      }
    }
  }

  /** Spends time on a step; gives what is left once it is over, and nothing while it goes on. */
  #do(step: Step, time: number, hurry: number): number {
    const { group } = this.robot;
    if (step.kind === "settle") return this.#sitDown(step.spot, time);
    if (step.kind === "act") {
      if (this.#spent === 0) this.robot.pose(step.pose);
      this.#face(step.facing, time);
      this.#spent += time;
      if (this.#spent < step.seconds) return 0;
      step.done();
      return Math.max(this.#spent - step.seconds, Number.EPSILON);
    }
    if (step.kind === "wait") return this.#wait(step.wait, time);
    const height = Math.max(0, group.position.y - RISING * time);
    this.robot.pose(step.desk === null ? POSES.walk : POSES.push);
    const way = new Vector3(step.to.x - group.position.x, 0, step.to.z - group.position.z);
    const far = way.length();
    if (far > ARRIVED) group.rotation.y = turnTo(group.rotation.y, Math.atan2(way.x, way.z), Math.min(1, TURN * time));
    const speed = PACE * hurry;
    const reach = speed * time;
    if (far > reach) group.position.add(way.multiplyScalar(reach / far));
    else group.position.set(step.to.x, 0, step.to.z);
    group.position.y = height;
    if (step.desk !== null) {
      const { y } = group.rotation;
      step.desk.push(group.position.x + Math.sin(y) * AHEAD, group.position.z + Math.cos(y) * AHEAD, y);
    }
    return far > reach ? 0 : Math.max(time - far / speed, Number.EPSILON);
  }

  /** A wait that is over gives back all the time it was given; one that goes on uses it up. */
  #wait(wait: Wait, time: number): number {
    if (wait.until()) {
      wait.done?.(true);
      return time;
    }
    if (this.#spent === 0) this.robot.pose(wait.pose);
    this.#face(wait.facing, time);
    this.#spent += time;
    if (this.#spent < wait.longest) return 0;
    wait.done?.(false);
    return Math.max(this.#spent - wait.longest, Number.EPSILON);
  }
}
