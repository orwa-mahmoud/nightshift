import { Color, Group, Mesh, MeshBasicMaterial, PlaneGeometry, type Object3D, Sprite, Vector3 } from "three";
import type { Figure } from "../cast";
import { type DirectedFigure, type Gaze, gazeAlong, type Posture } from "./figure";
import { MATERIALS } from "./palette";
import { at, badge, ball, block, capsule, named, nameTag, picture, post, type Solid } from "./shapes";

const EYES = "#8ff2ff";
const SIZE = 1.22;
const EASE = 10;

/** What a figure is doing with itself where it stands or sits. */
export const POSES = { read: "read", queue: "queue", write: "write", stamp: "stamp", stand: "stand", walk: "walk", push: "push", reach: "reach", type: "type", sleep: "sleep", wait: "wait", weary: "weary", lost: "lost", slump: "slump", lie: "lie" } as const;
export type Pose = (typeof POSES)[keyof typeof POSES];
const SEATED: ReadonlySet<Pose> = new Set([POSES.read, POSES.stamp, POSES.type, POSES.sleep, POSES.wait, POSES.weary, POSES.lost, POSES.slump]);
/** Somebody who is unwell: its eyes are dim and it does nothing. */
const UNWELL: ReadonlySet<Pose> = new Set([POSES.slump, POSES.lie]);

/** What a pose moves by: the clock, how long the pose has been held, the figure's own rhythm, and its step and breath. */
interface Beat {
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
const ARMS: Readonly<Record<Pose, (beat: Beat) => readonly [number, number]>> = {
  read: ({ flick }) => [-1.81 + flick * 0.21, -1.91 - flick * 0.2],
  queue: () => [-1.38, -1.47],
  write: ({ time }) => [-0.31, -2.66 + 0.041 * Math.cos(time * 19)],
  stamp: ({ held }) => [-1.4, -2.38 + 1.14 * Math.sin(Math.min(1, held * 2.8) * Math.PI)],
  stand: () => [0, 0],
  walk: ({ stride }) => [stride, -stride],
  push: () => [-1.35, -1.35],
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
const NOD: Moves = { write: () => -0.55, read: overAPaper, stamp: overAPaper, slump: () => 0.95, weary: () => 0.5, sleep: ({ breath }) => 0.42 + breath * 0.03, type: () => 0.1 };
/** Where its head turns; ahead in any other pose. */
const GAZE: Moves = {
  lost: ({ time }) => Math.sin(time * 6) * 0.5,
  read: ({ time }) => Math.sin(time * 5) * 0.19,
  queue: ({ time, phase }) => Math.sin(time * 2 + phase) * 0.47,
  type: ({ time, phase }) => Math.sin(time * 0.7 + phase) * 0.18,
};
/** How far its body leans over. */
const LEAN: Moves = { slump: () => 0.42, weary: () => 0.14 };
/** How far the hand that writes swings out. */
const PEN: Moves = { write: ({ time }) => Math.sin(time * 8) * 0.091, stamp: () => 0.45 };

/** How a paper is held: its height, its distance, and how it tilts and turns. */
interface Hold {
  readonly height: number;
  readonly away: number;
  readonly tilt: number;
  readonly turn: number;
}
const HELD: Hold = { height: 0.6, away: 0.37, tilt: -0.23, turn: 0 };
const PAPER: Partial<Readonly<Record<Pose, (beat: Beat) => Hold>>> = {
  queue: () => HELD,
  read: ({ time, flick }) => ({ height: 0.707 + 0.026 * flick, away: 0.43, tilt: -0.74 + 0.3 * flick, turn: 0.105 * Math.sin(time * 4) }),
  stamp: () => ({ ...HELD, height: 0.52, tilt: -1.52 }),
};

const NAME_HEIGHT = 1.66;
/** Where it hangs on the back of the head: how high, and how far toward the person. */
const NAME_BEHIND = { height: 1.12, before: 0.34 } as const;
/** Where its name floats when the pose has no room for it at the usual height. */
const NAME_AT: Partial<Readonly<Record<Pose, number>>> = { lie: 0.75, queue: 1.95 };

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
  readonly #contact: Mesh<PlaneGeometry, MeshBasicMaterial>;
  readonly #head = new Group();
  readonly #eyes: Solid[];
  readonly #arms: Object3D[];
  readonly #hands: readonly [Group, Group] = [new Group(), new Group()];
  readonly #grip = new Group();
  /** What another part of the scene has it do; null for each part left to itself. */
  #posture: Posture | null = null;
  #gaze: Gaze | "place" | null = null;
  /** The place it looks at while its gaze is one, and what works the way there out. */
  readonly #sight = new Vector3();
  readonly #way = new Vector3();
  /** Which way its chair faced before it was turned on it. */
  #faced: number | null = null;
  #turn: number | null = null;
  /** Whether it moves into what it is told, rather than taking it at once. */
  eases = true;
  readonly #legs: Object3D[];
  readonly #cap = new Group();
  readonly #paper: Solid;
  readonly #sleeps: Sprite[];
  readonly #tag: Sprite;
  readonly #notes = new Group();
  /** Whether its name hangs on the back of its head while it sits, rather than over it. */
  namedBehind = false;
  /** How far its name stands above its place, where the names of those beside it would meet it. */
  nameRaised = 0;
  #task: string | null = null;
  #word: string | null = null;
  #pose: Pose = POSES.stand;
  readonly #marker = new Group();
  readonly #extension = post(0.023, 0.016, 1, MATERIALS.metal);
  readonly #seal = new Group();
  readonly #phase: number;
  #carrying = false;
  #elapsed = 0;

  constructor(readonly figure: Figure, name: string) {
    const { colour: color } = figure;
    this.#phase = Array.from(figure.id).reduce((sum, c) => (sum * 31 + (c.codePointAt(0) ?? 0)) % 997, 0) / 63;
    const shade = picture(96, (ctx, size) => {
      const r = size / 2;
      const gradient = ctx.createRadialGradient(r, r, 0, r, r, r);
      gradient.addColorStop(0, "rgba(45,23,48,0.47)");
      gradient.addColorStop(1, "rgba(45,23,48,0)");
      ctx.fillStyle = gradient;
      ctx.fillRect(0, 0, size, size);
    });
    this.#contact = new Mesh(new PlaneGeometry(1, 0.66), new MeshBasicMaterial({ map: shade, transparent: true, depthWrite: false }));
    this.#contact.rotation.x = -Math.PI / 2;
    this.#contact.position.y = 0.006;
    this.group.add(this.#contact);
    this.body = at(capsule(0.23, 0.2, color, { roughness: 0.4 }), 0, 0.47, 0);
    this.group.add(this.body, at(block(0.2, 0.13, 0.05, MATERIALS.shell, 0.03), 0, 0.5, 0.21));
    const trim = MATERIALS.visor;
    this.group.add(at(block(0.13, 0.045, 0.02, trim, 0.01), 0, 0.5, 0.239),
      at(block(0.055, 0.021, 0.012, EYES, 0.006, { emissive: new Color(EYES) }), -0.02, 0.5, 0.252),
      at(post(0.134, 0.156, 0.09, trim), 0, 0.762, 0));
    this.#legs = [-1, 1].map((side) => {
      const hip = at(new Group(), side * 0.11, 0.24, 0);
      hip.add(at(capsule(0.06, 0.1, MATERIALS.metal), 0, -0.13, 0));
      hip.add(at(block(0.15, 0.099, 0.21, trim, 0.046), 0, -0.19, 0.038));
      this.group.add(hip);
      return hip;
    });

    this.#head.position.y = 0.95;
    (LOOKS[figure.host] ?? plainLook)(this.#head, color);
    this.#head.add(at(block(0.44, 0.25, 0.085, MATERIALS.visor, 0.042, { roughness: 0.2 }), 0, 0.01, 0.215));
    this.#eyes = [-0.09, 0.09].map((x) => at(ball(0.038, EYES, { emissive: new Color(EYES), emissiveIntensity: 1.6 }), x, 0.018, 0.265));
    this.#head.add(...this.#eyes);
    // The coordinator's cap, put on whoever has the shift.
    this.#cap.add(at(post(0.2, 0.26, 0.13, MATERIALS.cap), 0, 0.24, 0), at(block(0.32, 0.03, 0.22, MATERIALS.cap, 0.014), 0, 0.19, 0.26));
    this.#cap.add(at(post(0.265, 0.27, 0.042, trim), 0, 0.193, 0),
      at(block(0.12, 0.078, 0.05, MATERIALS.shell, 0.02), 0, 0.25, 0.229));
    this.#cap.visible = false;
    this.#head.add(this.#cap);
    this.group.add(this.#head);

    this.#hands[1].add(this.#grip);
    this.#arms = [-1, 1].map((side) => {
      const shoulder = at(new Group(), side * 0.27, 0.6, 0);
      shoulder.add(at(capsule(0.05, 0.2, color, { roughness: 0.4 }), 0, -0.13, 0));
      shoulder.add(at(ball(0.067, trim), 0, -0.26, 0),
        at(block(0.123, 0.117, 0.14, MATERIALS.shell, 0.05), 0, -0.318, 0),
        at(this.#hands[side < 0 ? 0 : 1], 0, -0.318, 0));
      if (side > 0) {
        this.#marker.add(at(post(0.017, 0.017, 0.2, MATERIALS.cap), 0, 0, 0),
          at(post(0.018, 0, 0.045, trim), 0, -0.12, 0));
        this.#marker.position.set(0, -0.36, 0);
        this.#seal.add(at(post(0.047, 0.032, 0.105, MATERIALS.pot), 0, 0, 0),
          at(block(0.13, 0.055, 0.1, trim, 0.01), 0, -0.078, 0));
        this.#seal.position.set(0, -0.34, 0);
        this.#seal.rotation.x = 1.6;
        shoulder.add(this.#marker, this.#seal, this.#extension);
      }
      this.group.add(shoulder);
      return shoulder;
    });
    this.#paper = at(block(0.456, 0.42, 0.015, MATERIALS.paper, 0.006), 0, 0.62, 0.38);
    this.#paper.rotation.x = -0.35;
    this.#paper.visible = false;
    for (const side of [-1, 1]) {
      for (const [row, width] of [0.19, 0.35, 0.28, 0.33, 0.22].entries()) {
        this.#paper.add(at(block(width, row === 0 ? 0.049 : 0.015, 0.004, row === 0 ? color : MATERIALS.metal),
          (width - 0.35) * 0.5 * side, 0.137 - row * 0.066, side * 0.009));
      }
    }
    this.group.add(this.#paper);

    this.#sleeps = [0.34, 0.26].map((scale) => badge("z", "#ffffff", null, scale));
    this.group.add(...this.#sleeps);
    this.#tag = named(`name:${figure.id}`, at(nameTag(name, color, 0.3), 0, NAME_HEIGHT, 0));
    this.group.add(this.#tag, this.#notes);
    this.group.scale.setScalar(SIZE);
    this.pose(POSES.stand);
  }

  /** Scenery has no name to show. */
  hideName(): void {
    this.#tag.removeFromParent();
  }

  /** What it is there for, written under its name; null for nothing. */
  task(text: string | null): void {
    if (text === this.#task) return;
    this.#task = text;
    this.#write();
  }

  /** A word about it over its name, such as why it left; null for none. */
  say(text: string | null): void {
    if (text === this.#word) return;
    this.#word = text;
    this.#write();
  }

  #write(): void {
    for (const note of this.#notes.children.slice()) {
      note.removeFromParent();
      if (note instanceof Sprite) {
        note.material.map?.dispose();
        note.material.dispose();
      }
    }
    if (this.#task !== null) this.#notes.add(named(`name:${this.figure.id}:task`, at(nameTag(this.#task, MATERIALS.ink, 0.23), 0, -0.28, 0)));
    if (this.#word !== null) this.#notes.add(at(nameTag(this.#word, MATERIALS.pot, 0.27), 0, 0.3, 0));
  }

  wearCap(on: boolean): void {
    this.#cap.visible = on;
  }

  /** Whether it carries a paper in front of it. */
  carry(on: boolean): void {
    this.#carrying = on;
    this.#paper.visible = on;
  }

  /** The figure for whoever directs it where it sits. */
  readonly directed: DirectedFigure = {
    head: this.#head,
    hands: this.#hands,
    pose: (posture) => {
      const given = this.#posture !== null && posture === null;
      this.#posture = posture;
      if (given) for (const arm of this.#arms) arm.rotation.z = 0;
      this.#showPaper();
      this.#heed(given);
    },
    gaze: (gaze) => {
      const given = this.#gaze !== null && gaze === null;
      if (gaze !== null && "at" in gaze) {
        this.#sight.copy(gaze.at);
        this.#gaze = "place";
      } else this.#gaze = gaze;
      this.#heed(given);
    },
    hold: (prop) => {
      if (prop === (this.#grip.children[0] ?? null)) return;
      this.#grip.clear();
      if (prop !== null) this.#grip.add(prop);
      this.#heed();
    },
    turn: (facing) => {
      const { rotation } = this.group;
      if (facing !== null) this.#faced ??= rotation.y;
      else if (this.#faced !== null) {
        rotation.y = this.#faced;
        this.#faced = null;
      }
      this.#turn = facing;
      this.#heed();
    },
  };

  /** Leaves it to itself again, its hands empty: whoever directed it has no more say. */
  release(): void {
    this.directed.pose(null);
    this.directed.gaze(null);
    this.directed.hold(null);
    this.directed.turn(null);
  }

  /** Takes what it was just told at once where nothing moves; otherwise the next frames ease into it. */
  #heed(givenBack = false): void {
    if (this.eases) return;
    if (givenBack) this.live(0, 1);
    else this.#obey(1);
  }

  /** Goes `share` of the way into the posture, the gaze and the turn it was given. */
  #obey(share: number): void {
    if (this.#posture !== null) {
      const { arms, lean } = this.#posture;
      for (const [index, { rotation }] of this.#arms.entries()) {
        const { raise, out } = arms[index === 0 ? 0 : 1];
        rotation.x += (raise - rotation.x) * share;
        rotation.z += (out - rotation.z) * share;
      }
      this.body.rotation.x += (lean - this.body.rotation.x) * share;
    }
    if (this.#turn !== null) this.group.rotation.y += Math.atan2(Math.sin(this.#turn - this.group.rotation.y), Math.cos(this.#turn - this.group.rotation.y)) * share;
    this.#grip.rotation.x = -(this.#arms[1]?.rotation.x ?? 0);
    if (this.#gaze === null) return;
    const { nod, turn, tilt } = this.#gaze === "place" ? gazeAlong(this.group.worldToLocal(this.#way.copy(this.#sight)).sub(this.#head.position)) : this.#gaze;
    const { rotation } = this.#head;
    rotation.x += (nod - rotation.x) * share;
    rotation.y += (turn - rotation.y) * share;
    rotation.z += (tilt - rotation.z) * share;
  }

  /** Whether there is something to see at it: it reads or writes, or acts a part at its desk. */
  get engaged(): boolean {
    return this.#posture !== null || this.#pose === POSES.read || this.#pose === POSES.write || this.#pose === POSES.queue;
  }

  get seated(): boolean {
    return SEATED.has(this.#pose);
  }

  /** Takes a pose; its limbs follow in the next frames, or at once where `still`. */
  pose(pose: Pose, still = false): void {
    if (pose !== this.#pose) this.#elapsed = 0;
    this.#pose = pose;
    this.#contact.visible = !this.seated;
    this.#marker.visible = pose === POSES.write;
    this.#extension.visible = this.#marker.visible;
    this.#tag.visible = !this.#marker.visible;
    this.#seal.visible = pose === POSES.stamp;
    const asleep = pose === POSES.sleep || UNWELL.has(pose);
    for (const eye of this.#eyes) {
      eye.material.emissiveIntensity = asleep ? 0.15 : 1.6;
      eye.scale.y = asleep ? 0.18 : 1;
    }
    for (const sleep of this.#sleeps) sleep.visible = pose === POSES.sleep;
    if (still) this.live(0, 1);
  }

  /** Moves its limbs for the pose it has: it strides, types, reaches up, or breathes in its sleep. */
  live(time: number, passed: number): void {
    this.#elapsed += passed;
    const ease = Math.min(1, EASE * passed);
    const step = time * 12 + this.#phase;
    const striding = this.#pose === POSES.walk || this.#pose === POSES.push;
    const beat: Beat = {
      time,
      held: this.#elapsed,
      phase: this.#phase,
      stride: striding ? Math.sin(step) * 0.75 : 0,
      breath: Math.sin(time * 1.6 + this.#phase),
      flick: Math.sin(Math.min(1, this.#elapsed * 1.9) * Math.PI),
    };
    this.#stretchMarker();
    this.#floatName(ease);
    this.#holdPaper(beat);
    this.#moveLimbs(beat, ease);
    this.#moveHead(beat, ease);
    this.#head.position.y = 0.95 + (striding ? Math.abs(Math.sin(step)) * 0.04 : beat.breath * 0.008);
    this.#breathe(time);
    this.#obey(this.eases ? ease : 1);
  }

  /** The marker reaches out to the board as the writing starts. */
  #stretchMarker(): void {
    if (!this.#marker.visible) return;
    const length = 0.89 * Math.min(1, this.#elapsed * 4);
    this.#extension.scale.y = length;
    this.#extension.position.y = -0.34 - length / 2;
    this.#marker.position.y = -0.36 - length;
  }

  #floatName(ease: number): void {
    // Somebody lying down keeps its name over it: up is along its front then.
    const lying = this.#pose === POSES.lie;
    const behind = this.namedBehind && this.seated;
    // Toward the person, whichever way the chair is turned.
    const { y: turned } = this.group.rotation;
    const before = behind ? NAME_BEHIND.before : 0;
    const height = behind ? NAME_BEHIND.height : (NAME_AT[this.#pose] ?? NAME_HEIGHT) + this.nameRaised;
    this.#tag.position.lerp(new Vector3(-Math.sin(turned) * before, height, lying ? 0.85 : Math.cos(turned) * before), ease);
    this.#notes.position.copy(this.#tag.position);
    this.#notes.rotation.x = lying ? Math.PI / 2 : 0;
    this.#notes.visible = this.#tag.visible;
  }

  #holdPaper(beat: Beat): void {
    const hold = PAPER[this.#pose];
    this.#showPaper();
    const { height, away, tilt, turn } = hold?.(beat) ?? HELD;
    this.#paper.position.y = height;
    this.#paper.position.z = away;
    this.#paper.rotation.x = tilt;
    this.#paper.rotation.z = turn;
  }

  /** Its own paper is put away while somebody directs it, who brings the one of the scene. */
  #showPaper(): void {
    this.#paper.visible = this.#posture === null && (PAPER[this.#pose] !== undefined || this.#carrying);
  }

  #moveLimbs(beat: Beat, ease: number): void {
    const [left, right] = ARMS[this.#pose](beat);
    const held = this.#carrying && (this.#pose === POSES.stand || this.#pose === POSES.walk || this.#pose === POSES.push) ? -1.49 : null;
    const toward = (limb: Object3D | undefined, angle: number): void => { if (limb !== undefined) limb.rotation.x += (angle - limb.rotation.x) * ease; };
    toward(this.#legs[0], this.seated ? -1.45 : -beat.stride);
    toward(this.#legs[1], this.seated ? -1.45 : beat.stride);
    if (this.#posture !== null) return;
    toward(this.#arms[0], held ?? left);
    toward(this.#arms[1], held ?? right);
    const penArm = this.#arms[1];
    if (penArm !== undefined) penArm.rotation.z = PEN[this.#pose]?.(beat) ?? 0;
    this.body.rotation.x += ((LEAN[this.#pose]?.(beat) ?? 0) - this.body.rotation.x) * ease;
  }

  #moveHead(beat: Beat, ease: number): void {
    const asleep = this.#pose === POSES.sleep || UNWELL.has(this.#pose);
    const awake = (beat.time + this.#phase) % 3.8 < 0.11 ? 0.18 : 1.4;
    for (const eye of this.#eyes) eye.scale.y = asleep ? 0.14 : awake;
    const { rotation, position } = this.#head;
    position.z += ((this.#pose === POSES.slump ? 0.2 : 0) - position.z) * ease;
    if (this.#gaze !== null) return;
    rotation.x += ((NOD[this.#pose]?.(beat) ?? 0) - rotation.x) * ease;
    rotation.y += ((GAZE[this.#pose]?.(beat) ?? 0) - rotation.y) * ease;
    rotation.z += ((asleep ? 0.16 : 0) - rotation.z) * ease;
  }

  /** The breath of a sleeper, rising from it. */
  #breathe(time: number): void {
    for (const [index, sleep] of this.#sleeps.entries()) {
      const rise = (time * 0.35 + this.#phase + index * 0.5) % 1;
      sleep.position.set(0.26 + rise * 0.16, 1.12 + rise * 0.42, 0.1);
      sleep.material.opacity = Math.sin(rise * Math.PI);
    }
  }
}
