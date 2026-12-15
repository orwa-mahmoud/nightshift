import { Color, Group, type Object3D, type Sprite, Vector3 } from "three";
import { COORDINATOR, type FloorWorker, WORKER_STATES } from "../replay";
import { type FloorPalette, MATERIALS } from "./palette";
import { at, badge, ball, block, capsule, post, type Solid } from "./shapes";

const EYES = "#8ff2ff";
/** How much of the way to its place a robot covers in one second, as a rate that slows as it nears. */
const PACE = 3.2;
const TURN = 8;
/** Tall enough to look over its desk. */
const SIZE = 1.28;
/** Closer than this it has arrived, and turns to its desk. */
const ARRIVED = 0.06;

/** One agent as a small robot in its role's colour; the coordinator wears the shift's cap. */
export class Robot {
  readonly group = new Group();
  readonly body: Solid;
  readonly target = new Vector3();
  facing = 0;
  readonly #eyes: Solid[];
  readonly #head = new Group();
  readonly #arms: Object3D[];
  readonly #tip: Solid;
  readonly #sleeps: Sprite;
  #working = false;

  constructor(readonly role: FloorWorker["role"], palette: FloorPalette) {
    const color = palette.worker[role];
    this.body = at(capsule(0.23, 0.2, color, { roughness: 0.4 }), 0, 0.47, 0);
    this.group.add(this.body);
    this.group.add(at(block(0.2, 0.13, 0.05, MATERIALS.shell, 0.03), 0, 0.5, 0.21));
    for (const side of [-1, 1]) this.group.add(at(capsule(0.06, 0.06, MATERIALS.metal), side * 0.11, 0.1, 0));

    this.#head.position.y = 0.95;
    this.#head.add(block(0.5, 0.4, 0.42, MATERIALS.shell, 0.16, { roughness: 0.35 }));
    this.#head.add(at(block(0.4, 0.22, 0.04, MATERIALS.visor, 0.02, { roughness: 0.2 }), 0, 0.01, 0.2));
    this.#eyes = [-0.09, 0.09].map((x) => at(ball(0.036, EYES, { emissive: new Color(EYES), emissiveIntensity: 1.6 }), x, 0.01, 0.225));
    this.#head.add(...this.#eyes);
    for (const side of [-1, 1]) {
      const ear = at(post(0.07, 0.07, 0.05, color), side * 0.26, 0, 0);
      ear.rotation.z = Math.PI / 2;
      this.#head.add(ear);
    }
    this.#head.add(at(post(0.012, 0.012, 0.14, MATERIALS.metal), 0, 0.26, 0));
    this.#tip = at(ball(0.045, color, { emissive: new Color(color), emissiveIntensity: 0.5 }), 0, 0.35, 0);
    this.#head.add(this.#tip);
    if (role === COORDINATOR) {
      this.#head.add(at(post(0.2, 0.25, 0.12, "#f2b04c"), 0, 0.21, 0));
      this.#head.add(at(block(0.3, 0.03, 0.2, "#f2b04c", 0.014), 0, 0.17, 0.24));
    }
    this.group.add(this.#head);

    this.#arms = [-1, 1].map((side) => {
      const shoulder = at(new Group(), side * 0.27, 0.6, 0);
      shoulder.add(at(capsule(0.05, 0.18, color, { roughness: 0.4 }), 0, -0.12, 0));
      this.group.add(shoulder);
      return shoulder;
    });
    this.#sleeps = at(badge("z", "#ffffff", null, 0.42), 0.28, 1.4, 0);
    this.#sleeps.visible = false;
    this.group.add(this.#sleeps);
    this.group.scale.setScalar(SIZE);
  }

  show(worker: FloorWorker, palette: FloorPalette): void {
    const paused = worker.state === WORKER_STATES.paused;
    const color = paused ? palette.paused : palette.worker[worker.role];
    this.body.material.color.set(color);
    this.#tip.material.color.set(color);
    this.#tip.material.emissive.set(color);
    for (const eye of this.#eyes) eye.material.emissiveIntensity = paused ? 0.1 : 1.6;
    this.#sleeps.visible = paused;
    this.#working = worker.state === WORKER_STATES.working && worker.itemId !== null;
  }

  /** Stands at its place at once, for someone who asked the app to hold still. */
  settle(): void {
    this.group.position.copy(this.target);
    this.group.rotation.y = this.facing;
  }

  /** Walks to its place, then works there: it hops as it goes, types as it works, and looks about. */
  live(time: number, passed: number): void {
    const { position, rotation } = this.group;
    const left = new Vector3(this.target.x - position.x, 0, this.target.z - position.z);
    const walking = left.length() > ARRIVED;
    if (walking) position.add(left.multiplyScalar(Math.min(1, PACE * passed)));
    const toward = walking ? Math.atan2(this.target.x - position.x, this.target.z - position.z) : this.facing;
    const turn = Math.atan2(Math.sin(toward - rotation.y), Math.cos(toward - rotation.y));
    rotation.y += turn * Math.min(1, TURN * passed);

    position.y = this.target.y + (walking ? Math.abs(Math.sin(time * 11)) * 0.12 : Math.sin(time * 1.8 + this.facing) * 0.012);
    const [left_, right] = this.#arms;
    const swing = walking ? Math.sin(time * 11) * 0.8 : 0;
    const typing = !walking && this.#working;
    if (left_ !== undefined) left_.rotation.x = typing ? -1.15 + Math.sin(time * 14) * 0.18 : swing;
    if (right !== undefined) right.rotation.x = typing ? -1.15 + Math.sin(time * 14 + 1.7) * 0.18 : -swing;
    this.#head.rotation.y = typing ? Math.sin(time * 0.7 + position.x) * 0.22 : 0;
    this.#head.rotation.x = typing ? 0.12 : 0;
    if (this.#sleeps.visible) {
      const rise = (time * 0.5) % 1;
      this.#sleeps.position.y = 1.3 + rise * 0.35;
      this.#sleeps.material.opacity = 1 - rise;
    }
  }
}
