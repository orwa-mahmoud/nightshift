import { Vector3 } from "three";
import type { Desk } from "./desk";
import { type Pose, POSES, type Robot } from "./robot";

const PACE = 5.2;
const TURN = 12;
const ARRIVED = 0.05;
/** How far ahead of it a figure pushes its desk. */
const AHEAD = 1.05;
/** With more than this left to do, a figure hurries, and the more the faster. */
const UNHURRIED = 6;

/** A place to be, and which way to face and what to do there. */
export interface Spot {
  readonly at: Vector3;
  readonly facing: number;
  readonly pose: Pose;
}

type Step =
  | { readonly kind: "walk"; readonly to: Vector3; readonly desk: Desk | null }
  | { readonly kind: "act"; readonly pose: Pose; readonly facing: number | null; readonly seconds: number; readonly done: () => void }
  | { readonly kind: "settle"; readonly spot: Spot };

const turnTo = (from: number, to: number, share: number): number => from + Math.atan2(Math.sin(to - from), Math.cos(to - from)) * share;

/** What one figure has to do, one thing after another: walk, push its desk, take a paper, tick a box, sit down. */
export class Errands {
  readonly #steps: Step[] = [];
  #spent = 0;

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

  settle(spot: Spot): this {
    this.#steps.push({ kind: "settle", spot });
    return this;
  }

  /** Drops everything and is at its place at once. */
  jump(spot: Spot): void {
    this.#steps.length = 0;
    this.#spent = 0;
    this.#take(spot);
    this.robot.pose(spot.pose, true);
  }

  #take(spot: Spot): void {
    this.robot.group.position.copy(spot.at);
    this.robot.group.rotation.y = spot.facing;
    this.robot.pose(spot.pose);
  }

  live(passed: number, pace: number): void {
    let left = passed * pace * Math.max(1, this.#steps.length / UNHURRIED);
    while (left > 0) {
      const [step] = this.#steps;
      if (step === undefined) return;
      left = this.#do(step, left);
      if (left > 0) {
        this.#steps.shift();
        this.#spent = 0;
      }
    }
  }

  /** Spends time on a step; gives what is left once it is over, and nothing while it goes on. */
  #do(step: Step, time: number): number {
    const { group } = this.robot;
    if (step.kind === "settle") {
      this.#take(step.spot);
      return time;
    }
    if (step.kind === "act") {
      if (this.#spent === 0) this.robot.pose(step.pose);
      if (step.facing !== null) group.rotation.y = turnTo(group.rotation.y, step.facing, Math.min(1, TURN * time));
      this.#spent += time;
      if (this.#spent < step.seconds) return 0;
      step.done();
      return Math.max(this.#spent - step.seconds, Number.EPSILON);
    }
    group.position.y = 0;
    this.robot.pose(step.desk === null ? POSES.walk : POSES.push);
    const way = new Vector3(step.to.x - group.position.x, 0, step.to.z - group.position.z);
    const far = way.length();
    if (far > ARRIVED) group.rotation.y = turnTo(group.rotation.y, Math.atan2(way.x, way.z), Math.min(1, TURN * time));
    const reach = PACE * time;
    if (far > reach) group.position.add(way.multiplyScalar(reach / far));
    else group.position.set(step.to.x, 0, step.to.z);
    if (step.desk !== null) {
      const { y } = group.rotation;
      step.desk.push(group.position.x + Math.sin(y) * AHEAD, group.position.z + Math.cos(y) * AHEAD, y);
    }
    return far > reach ? 0 : Math.max(time - far / PACE, Number.EPSILON);
  }
}
