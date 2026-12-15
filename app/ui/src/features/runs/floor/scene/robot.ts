import { Color, Group, type Object3D, type Sprite } from "three";
import type { Figure } from "../cast";
import { MATERIALS } from "./palette";
import { at, badge, ball, block, capsule, nameTag, post, type Solid } from "./shapes";

const EYES = "#8ff2ff";
const SIZE = 1.22;
const EASE = 10;

/** What a figure is doing with itself where it stands or sits. */
export const POSES = { stand: "stand", walk: "walk", push: "push", reach: "reach", type: "type", sleep: "sleep", wait: "wait" } as const;
export type Pose = (typeof POSES)[keyof typeof POSES];
const SEATED: ReadonlySet<Pose> = new Set([POSES.type, POSES.sleep, POSES.wait]);

/** Each agent's head has its own shape and crown, so two are told apart before their names are read. */
const LOOKS: Readonly<Record<string, (head: Group, color: string) => void>> = {
  claude: (head, color) => {
    head.add(block(0.52, 0.42, 0.44, MATERIALS.shell, 0.2, { roughness: 0.35 }));
    // A sprout of two leaves.
    head.add(at(post(0.014, 0.014, 0.14, color), 0, 0.27, 0));
    for (const side of [-1, 1]) {
      const leaf = at(ball(0.075, color), side * 0.07, 0.36, 0);
      leaf.scale.set(1, 0.45, 0.6);
      leaf.rotation.z = side * 0.5;
      head.add(leaf);
    }
  },
  codex: (head, color) => {
    head.add(block(0.5, 0.42, 0.42, MATERIALS.shell, 0.07, { roughness: 0.35 }));
    // Headphones.
    head.add(at(block(0.6, 0.05, 0.09, color, 0.024), 0, 0.25, 0));
    for (const side of [-1, 1]) head.add(at(block(0.05, 0.26, 0.09, color, 0.024), side * 0.285, 0.13, 0), at(block(0.09, 0.22, 0.2, color, 0.04), side * 0.285, 0, 0));
  },
  cursor: (head, color) => {
    head.add(block(0.5, 0.4, 0.42, MATERIALS.shell, 0.12, { roughness: 0.35 }));
    // Two pointed ears.
    for (const side of [-1, 1]) {
      const ear = at(post(0.002, 0.1, 0.22, color), side * 0.17, 0.29, 0);
      ear.rotation.z = side * -0.18;
      head.add(ear);
    }
  },
  antigravity: (head, color) => {
    head.add(at(ball(0.27, MATERIALS.shell, { roughness: 0.35 }), 0, 0, 0));
    // A ring that floats over it.
    head.add(at(post(0.2, 0.2, 0.035, color, { emissive: new Color(color), emissiveIntensity: 0.7 }), 0, 0.37, 0));
  },
};

const plainLook = (head: Group, color: string): void => {
  head.add(block(0.5, 0.4, 0.42, MATERIALS.shell, 0.16, { roughness: 0.35 }));
  head.add(at(post(0.012, 0.012, 0.14, MATERIALS.metal), 0, 0.26, 0), at(ball(0.045, color, { emissive: new Color(color), emissiveIntensity: 0.6 }), 0, 0.35, 0));
};

/** One agent of the shift as a small robot: its model's colour, its host's look, and its name over it. */
export class Robot {
  readonly group = new Group();
  readonly body: Solid;
  readonly #head = new Group();
  readonly #eyes: Solid[];
  readonly #arms: Object3D[];
  readonly #legs: Object3D[];
  readonly #cap = new Group();
  readonly #paper: Solid;
  readonly #sleeps: Sprite[];
  readonly #tag: Sprite;
  #pose: Pose = POSES.stand;
  #phase: number;

  constructor(readonly figure: Figure, name: string) {
    const { colour: color } = figure;
    this.#phase = figure.id.length * 1.7;
    this.body = at(capsule(0.23, 0.2, color, { roughness: 0.4 }), 0, 0.47, 0);
    this.group.add(this.body, at(block(0.2, 0.13, 0.05, MATERIALS.shell, 0.03), 0, 0.5, 0.21));
    this.#legs = [-1, 1].map((side) => {
      const hip = at(new Group(), side * 0.11, 0.24, 0);
      hip.add(at(capsule(0.06, 0.1, MATERIALS.metal), 0, -0.13, 0));
      this.group.add(hip);
      return hip;
    });

    this.#head.position.y = 0.95;
    (LOOKS[figure.host] ?? plainLook)(this.#head, color);
    this.#head.add(at(block(0.4, 0.22, 0.04, MATERIALS.visor, 0.02, { roughness: 0.2 }), 0, 0.01, 0.215));
    this.#eyes = [-0.09, 0.09].map((x) => at(ball(0.038, EYES, { emissive: new Color(EYES), emissiveIntensity: 1.6 }), x, 0.01, 0.24));
    this.#head.add(...this.#eyes);
    // The coordinator's cap, put on whoever has the shift.
    this.#cap.add(at(post(0.2, 0.26, 0.13, MATERIALS.cap), 0, 0.24, 0), at(block(0.32, 0.03, 0.22, MATERIALS.cap, 0.014), 0, 0.19, 0.26));
    this.#cap.visible = false;
    this.#head.add(this.#cap);
    this.group.add(this.#head);

    this.#arms = [-1, 1].map((side) => {
      const shoulder = at(new Group(), side * 0.27, 0.6, 0);
      shoulder.add(at(capsule(0.05, 0.2, color, { roughness: 0.4 }), 0, -0.13, 0));
      this.group.add(shoulder);
      return shoulder;
    });
    this.#paper = at(block(0.3, 0.38, 0.015, MATERIALS.paper, 0.006), 0, 0.62, 0.38);
    this.#paper.rotation.x = -0.35;
    this.#paper.visible = false;
    this.group.add(this.#paper);

    this.#sleeps = [0.34, 0.26].map((scale) => badge("z", "#ffffff", null, scale));
    this.group.add(...this.#sleeps);
    this.#tag = at(nameTag(name, color, 0.26), 0, 1.66, 0);
    this.group.add(this.#tag);
    this.group.scale.setScalar(SIZE);
    this.pose(POSES.stand);
  }

  wearCap(on: boolean): void {
    this.#cap.visible = on;
  }

  /** Whether it carries a paper in front of it. */
  carry(on: boolean): void {
    this.#paper.visible = on;
  }

  get seated(): boolean {
    return SEATED.has(this.#pose);
  }

  /** Takes a pose; its limbs follow in the next frames, or at once where `still`. */
  pose(pose: Pose, still = false): void {
    this.#pose = pose;
    const asleep = pose === POSES.sleep;
    for (const eye of this.#eyes) {
      eye.material.emissiveIntensity = asleep ? 0.15 : 1.6;
      eye.scale.y = asleep ? 0.18 : 1;
    }
    for (const sleep of this.#sleeps) sleep.visible = asleep;
    if (still) this.live(0, 1);
  }

  /** Moves its limbs for the pose it has: it strides, types, reaches up, or breathes in its sleep. */
  live(time: number, passed: number): void {
    const ease = Math.min(1, EASE * passed);
    const toward = (node: Object3D | undefined, angle: number) => { if (node !== undefined) node.rotation.x += (angle - node.rotation.x) * ease; };
    const beat = time * 12 + this.#phase;
    const striding = this.#pose === POSES.walk || this.#pose === POSES.push;
    const stride = striding ? Math.sin(beat) * 0.75 : 0;
    const carrying = this.#paper.visible;
    const armsFor: Readonly<Record<Pose, readonly [number, number]>> = {
      stand: [0, 0],
      walk: [stride, -stride],
      push: [-1.35, -1.35],
      reach: [-0.2, -2.7 + Math.sin(time * 9) * 0.2],
      type: [-1.1 + Math.sin(time * 14) * 0.16, -1.1 + Math.sin(time * 14 + 1.7) * 0.16],
      wait: [-0.5, -0.5],
      sleep: [-0.35, -0.35],
    };
    const [left, right] = armsFor[this.#pose];
    const held = carrying && this.#pose !== POSES.reach ? -1.15 : null;
    toward(this.#arms[0], held ?? left);
    toward(this.#arms[1], held ?? right);
    toward(this.#legs[0], this.seated ? -1.45 : -stride);
    toward(this.#legs[1], this.seated ? -1.45 : stride);

    const asleep = this.#pose === POSES.sleep;
    const breath = Math.sin(time * 1.6 + this.#phase);
    toward(this.#head, asleep ? 0.42 + breath * 0.03 : this.#pose === POSES.type ? 0.1 : 0);
    this.#head.rotation.z += ((asleep ? 0.16 : 0) - this.#head.rotation.z) * ease;
    this.#head.rotation.y = this.#pose === POSES.type ? Math.sin(time * 0.7 + this.#phase) * 0.18 : 0;
    this.#head.position.y = 0.95 + (striding ? Math.abs(Math.sin(beat)) * 0.04 : breath * 0.008);
    this.#sleeps.forEach((sleep, index) => {
      const rise = (time * 0.35 + this.#phase + index * 0.5) % 1;
      sleep.position.set(0.26 + rise * 0.16, 1.12 + rise * 0.42, 0.1);
      sleep.material.opacity = Math.sin(rise * Math.PI);
    });
  }
}
