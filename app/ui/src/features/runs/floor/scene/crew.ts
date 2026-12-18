import { Group, Vector3 } from "three";
import type { Robot } from "./robot";
import { POSES, Robot as Figurine } from "./robot";
import { MATERIALS } from "./palette";
import { at, block, capsule } from "./shapes";

const PACE = 4.4;
const TURN = 10;
const ARRIVED = 0.06;
/** How long laying somebody on the stretcher takes. */
const LIFT = 0.9;
const CARRY_HEIGHT = 0.72;
const REACH = 1.25;

const CARE = "#e5484d";

/** A red cross, as the two wear it and the stretcher carries it. */
const cross = (size: number): Group => {
  const group = new Group();
  group.add(block(size, size / 3, 0.02, CARE, 0.005), block(size / 3, size, 0.02, CARE, 0.005));
  return group;
};

const turnTo = (from: number, to: number, share: number): number => from + Math.atan2(Math.sin(to - from), Math.cos(to - from)) * share;

/**
 * Two figures with a stretcher, who come in, take somebody who is unwell out of its seat and carry it
 * off. They are scenery: no agent of the shift, with no name, and nothing counts them or answers a click
 * on them.
 */
export class Crew {
  readonly group = new Group();
  readonly #bearers: readonly Figurine[];
  readonly #way: Vector3[];
  #phase: "coming" | "lifting" | "leaving" | "gone" = "coming";
  #spent = 0;
  /** Where the one they carry was lifted from. */
  readonly #from = new Vector3();

  #called = false;

  /** Once called they wait `late` seconds, come along `way`, and leave the way they came. */
  constructor(private readonly patient: Robot, private readonly way: readonly Vector3[], private late: number) {
    this.#bearers = [-1, 1].map((end) => {
      const bearer = new Figurine({ id: `crew${String(end)}`, host: "", name: null, colour: MATERIALS.shell, subagent: false, twin: null }, "");
      bearer.hideName();
      bearer.group.add(at(cross(0.16), 0, 0.56, 0.255));
      at(bearer.group, 0, 0, end * REACH);
      bearer.pose(POSES.push);
      this.group.add(bearer.group);
      return bearer;
    });
    for (const side of [-1, 1]) this.group.add(at(capsule(0.03, REACH * 2, MATERIALS.metal), side * 0.36, CARRY_HEIGHT, 0)).children.at(-1)?.rotateX(Math.PI / 2);
    this.group.add(at(block(0.72, 0.05, 1.75, MATERIALS.paper, 0.02), 0, CARRY_HEIGHT, 0));
    const [start] = way;
    if (start !== undefined) this.group.position.copy(start);
    this.#way = [...way];
    this.group.visible = false;
  }

  /** Somebody has slumped in its seat: they set off. */
  call(): void {
    this.#called = true;
  }

  /** They stand beside the seat, so whoever is in it can be lifted. */
  get here(): boolean {
    return this.#phase !== "coming";
  }

  /** The seat is free again. */
  get lifted(): boolean {
    return this.#phase === "leaving" || this.#phase === "gone";
  }

  get gone(): boolean {
    return this.#phase === "gone";
  }

  #walk(passed: number): boolean {
    const [next] = this.#way;
    if (next === undefined) return true;
    const { position, rotation } = this.group;
    const way = new Vector3(next.x - position.x, 0, next.z - position.z);
    const far = way.length();
    if (far > ARRIVED) rotation.y = turnTo(rotation.y, Math.atan2(way.x, way.z), Math.min(1, TURN * passed));
    const reach = PACE * passed;
    if (far > reach) position.add(way.multiplyScalar(reach / far));
    else {
      position.set(next.x, 0, next.z);
      this.#way.shift();
    }
    return false;
  }

  /** Lays the patient along the stretcher, `share` of the way from its seat. */
  #hold(share: number): void {
    const { group } = this.patient;
    const lying = new Vector3(0, CARRY_HEIGHT + 0.12, -0.75).applyAxisAngle(new Vector3(0, 1, 0), this.group.rotation.y).add(this.group.position);
    group.position.lerpVectors(this.#from, lying, share);
    group.rotation.set(-Math.PI / 2 * share, this.group.rotation.y, 0, "YXZ");
  }

  live(time: number, elapsed: number, pace: number): void {
    if (!this.#called) return;
    const passed = elapsed * pace;
    if (this.late > 0) {
      this.late -= passed;
      return;
    }
    if (this.#phase === "gone") return;
    this.group.visible = true;
    const walks = this.#phase !== "lifting";
    for (const bearer of this.#bearers) {
      bearer.pose(walks ? POSES.push : POSES.stand);
      bearer.live(time, passed);
    }
    if (this.#phase === "coming" && this.#walk(passed)) {
      this.#phase = "lifting";
      this.#from.copy(this.patient.group.position);
    }
    if (this.#phase === "lifting") {
      this.#spent += passed;
      this.#hold(Math.min(1, this.#spent / LIFT));
      if (this.#spent < LIFT) return;
      this.#phase = "leaving";
      this.#way.push(...[...this.way].reverse());
    }
    if (this.#phase === "leaving") {
      const out = this.#walk(passed);
      this.#hold(1);
      if (out) {
        this.#phase = "gone";
        this.group.visible = false;
        this.patient.group.visible = false;
      }
    }
  }
}
