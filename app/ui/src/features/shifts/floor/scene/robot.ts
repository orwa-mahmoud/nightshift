import { Color, Group, Matrix4, Mesh, MeshBasicMaterial, PlaneGeometry, type Object3D, type Sprite, Vector3 } from "three";
import type { Figure } from "../cast";
import { bandage } from "./first-aid";
import { type DirectedFigure, type Gaze, gazeAlong, type Posture } from "./figure";
import { dressHead } from "./looks";
import { Nameplate } from "./nameplate";
import { MATERIALS } from "./palette";
import { ARMS, type Beat, CARRIED, FREE_ARMED, GAZE, hasEyesShut, LEAN, NOD, PAPER_HELD, PEN, type Pose, POSES, SEATED, STRIDING } from "./poses";
import { at, badge, ball, block, capsule, fuse, named, picture, post, type Solid } from "./shapes";

const EYES = "#8ff2ff";
/** How much larger than its own measures a figure is drawn. */
export const SIZE = 1.22;
const EASE = 10;
/** How much of it comes into the room in a second. */
const ENTERS = 3;
/** Where it bends, and where its neck and shoulders are, from the ground. */
const HIPS = 0.3;
const NECK = 0.95;
const SHOULDER = { x: 0.27, y: 0.6 } as const;
const HAND = 0.318;
/** How far its legs swing, and the ground a pair of steps with them covers: its feet stand still on the floor. */
const SWING = 0.85;
const STEPS_COVER = 0.92;
/** A figure put somewhere else at once took no steps to get there. */
const LONGEST_STEP = 1;
/** How high its hands hang, and how far apart: where whatever two of them carry is held. */
export const GRIP = { height: (SHOULDER.y - HAND) * SIZE, apart: SHOULDER.x * SIZE } as const;
/** How long it is from its soles to the tip of whatever it wears, and how far its back is from its middle. */
const BODY = { length: 1.36, back: 0.27 } as const;
/** On its back, its middle over the origin and its crown toward -z: how it lies on whatever carries it. */
export const LYING = new Matrix4().makeRotationX(-Math.PI / 2).multiply(new Matrix4().makeTranslation(0, (-BODY.length / 2) * SIZE, BODY.back * SIZE));

/** Where its name is from the ground: over its head, or hanging on the back of its chair, clear of what it looks at. */
const NAME = { over: 1.42, queue: 1.72, chair: { height: 0.82, before: 0.42 }, lying: { along: 0.8, above: 0.42 } } as const;

/** One agent of the shift as a small robot: its model's colour, its host's look, and its name over it. */
export class Robot {
  readonly group = new Group();
  readonly body: Solid;
  readonly #contact: Mesh<PlaneGeometry, MeshBasicMaterial>;
  /** Everything over the hips, which bends as one. */
  readonly #torso = at(new Group(), 0, HIPS, 0);
  readonly #head = at(new Group(), 0, NECK - HIPS, 0);
  readonly #eyes: Solid[];
  readonly #arms: Object3D[];
  readonly #hands: readonly [Group, Group] = [at(new Group(), 0, -HAND, 0), at(new Group(), 0, -HAND, 0)];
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
  readonly #cap: Group;
  readonly #bandage = bandage();
  readonly #paper: Group;
  readonly #sleeps: Sprite[];
  /** The plate with its name and what it is there for. */
  readonly plate: Nameplate;
  /** Whether its name hangs on the back of its chair while it sits, rather than over it. */
  namedBehind = false;
  #task: string | null = null;
  #word: string | null = null;
  #pose: Pose = POSES.stand;
  readonly #marker = new Group();
  readonly #extension = post(0.023, 0.016, 1, MATERIALS.metal);
  readonly #seal = new Group();
  readonly #phase: number;
  #carrying = false;
  #elapsed = 0;
  #there = 1;
  #enters = false;
  /** The ground it has covered, and where it was when that was last counted. */
  #walked = 0;
  readonly #stood = new Vector3();
  readonly #stands = new Vector3();

  /** One without a name is scenery. */
  constructor(readonly figure: Figure, private readonly name: string | null) {
    const { colour: color } = figure;
    this.#phase = Array.from(figure.id).reduce((sum, c) => (sum * 31 + (c.codePointAt(0) ?? 0)) % 997, 0) / 63;
    this.#contact = contactShadow();
    this.body = at(capsule(0.23, 0.2, color, { roughness: 0.4 }), 0, 0.47 - HIPS, 0);
    dressHead(this.#head, figure.host, color);
    this.#head.add(at(block(0.44, 0.25, 0.085, MATERIALS.visor, 0.042, { roughness: 0.2 }), 0, 0.01, 0.215));
    this.#eyes = [-0.09, 0.09].map((x) => at(ball(0.038, EYES, { emissive: new Color(EYES), emissiveIntensity: 1.6 }), x, 0.018, 0.265));
    this.#cap = cap();
    this.#head.add(...this.#eyes, this.#cap, this.#bandage);
    fuse(this.#head, ...this.#eyes, this.#cap, this.#bandage);

    this.#hands[1].add(this.#grip);
    this.#arms = [-1, 1].map((side) => this.#arm(side, color));
    this.#paper = paper(color);
    this.#torso.add(this.body, chest(), this.#head, ...this.#arms, this.#paper);
    this.#legs = [-1, 1].map(leg);
    this.group.add(this.#contact, this.#torso, ...this.#legs);

    this.#sleeps = [0.34, 0.26].map((scale) => badge("z", "#ffffff", null, scale));
    this.plate = new Nameplate(color);
    named(`name:${figure.id}`, this.plate.sprite);
    this.plate.place.setY(NAME.over);
    this.group.add(...this.#sleeps);
    if (name !== null) this.group.add(this.plate.sprite);
    this.#write();
    this.presence(1);
    this.pose(POSES.stand);
  }

  /** An arm from its shoulder down; the right one keeps what it writes and stamps with. */
  #arm(side: number, color: string): Group {
    const shoulder = at(new Group(), side * SHOULDER.x, SHOULDER.y - HIPS, 0);
    shoulder.add(at(capsule(0.05, 0.2, color, { roughness: 0.4 }), 0, -0.13, 0), at(ball(0.067, MATERIALS.visor, { roughness: 0.4 }), 0, -0.26, 0), at(block(0.123, 0.117, 0.14, MATERIALS.shell, 0.05, { roughness: 0.4 }), 0, -HAND, 0));
    const hand = this.#hands[side < 0 ? 0 : 1];
    shoulder.add(hand);
    if (side > 0) {
      at(this.#marker, 0, -0.36, 0).add(at(post(0.017, 0.017, 0.2, MATERIALS.cap), 0, 0, 0), at(post(0.018, 0, 0.045, MATERIALS.visor), 0, -0.12, 0));
      at(this.#seal, 0, -0.34, 0).add(at(post(0.047, 0.032, 0.105, MATERIALS.pot), 0, 0, 0), at(block(0.13, 0.055, 0.1, MATERIALS.visor, 0.01), 0, -0.078, 0));
      this.#seal.rotation.x = 1.6;
      shoulder.add(this.#marker, this.#seal, this.#extension);
    }
    return fuse(shoulder, hand, this.#marker, this.#seal, this.#extension);
  }

  /** What it is there for, written under its name; null for nothing. */
  task(text: string | null): void {
    this.#task = text;
    this.#write();
  }

  /** A word about it over its name, such as why it left; null for none. */
  say(text: string | null): void {
    this.#word = text;
    this.#write();
  }

  #write(): void {
    if (this.name !== null) this.plate.write({ name: this.name, task: this.#task, word: this.#word });
  }

  /** How much of it is there: from 0, gone out of the room, to 1. */
  presence(share: number): void {
    this.#enters = false;
    this.#there = share;
    this.group.scale.setScalar(Math.max(share, Number.EPSILON) * SIZE);
    this.group.visible = share > 0;
  }

  /** Comes back into the room, over the next frames. */
  enter(): void {
    this.presence(Number.EPSILON);
    this.#enters = true;
  }

  wearCap(on: boolean): void {
    this.#cap.visible = on;
  }

  /** Its head in a bandage, for one that crashed on this shift. */
  wearBandage(on: boolean): void {
    this.#bandage.visible = on;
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
      this.#torso.rotation.x += (lean - this.#torso.rotation.x) * share;
    }
    if (this.#turn !== null) this.group.rotation.y += Math.atan2(Math.sin(this.#turn - this.group.rotation.y), Math.cos(this.#turn - this.group.rotation.y)) * share;
    this.#grip.rotation.x = -(this.#arms[1]?.rotation.x ?? 0) - this.#torso.rotation.x;
    if (this.#gaze === null) return;
    const { nod, turn, tilt } = this.#gaze === "place" ? gazeAlong(this.#torso.worldToLocal(this.#way.copy(this.#sight)).sub(this.#head.position)) : this.#gaze;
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
    this.#contact.visible = !this.seated && pose !== POSES.lie;
    this.#marker.visible = pose === POSES.write;
    this.#extension.visible = this.#marker.visible;
    this.plate.sprite.visible = !this.#marker.visible;
    this.#seal.visible = pose === POSES.stamp;
    const shut = hasEyesShut(pose);
    for (const eye of this.#eyes) {
      eye.material.emissiveIntensity = shut ? 0.15 : 1.6;
      eye.scale.y = shut ? 0.18 : 1;
    }
    for (const sleep of this.#sleeps) sleep.visible = pose === POSES.sleep;
    if (still) this.live(0, 1);
  }

  /** Moves its limbs for the pose it has: it strides, types, reaches up, or breathes in its sleep. */
  live(time: number, passed: number): void {
    this.#elapsed += passed;
    if (this.#enters) {
      this.presence(Math.min(1, this.#there + passed * ENTERS));
      this.#enters = this.#there < 1;
    }
    const ease = Math.min(1, EASE * passed);
    const striding = STRIDING.has(this.#pose);
    const step = this.#step(striding);
    const beat: Beat = {
      time,
      held: this.#elapsed,
      phase: this.#phase,
      stride: striding ? Math.sin(step) * SWING : 0,
      breath: Math.sin(time * 1.6 + this.#phase),
      flick: Math.sin(Math.min(1, this.#elapsed * 1.9) * Math.PI),
    };
    this.#stretchMarker();
    this.#placeName(ease);
    this.#holdPaper(beat);
    this.#moveLimbs(beat, ease);
    this.#moveHead(beat, ease);
    this.#torso.position.y = HIPS + (striding ? Math.abs(Math.cos(step)) * 0.035 : beat.breath * 0.006);
    this.#breathe(time);
    this.#obey(this.eases ? ease : 1);
  }

  /** How far it is through a pair of steps, by the ground it has covered. */
  #step(striding: boolean): number {
    const covered = this.#stood.distanceTo(this.group.getWorldPosition(this.#stands));
    this.#stood.copy(this.#stands);
    if (!striding) this.#walked = 0;
    else if (covered < LONGEST_STEP) this.#walked += covered;
    return (this.#walked / STEPS_COVER) * Math.PI * 2;
  }

  /** The marker reaches out to the board as the writing starts. */
  #stretchMarker(): void {
    if (!this.#marker.visible) return;
    const length = 0.89 * Math.min(1, this.#elapsed * 4);
    this.#extension.scale.y = length;
    this.#extension.position.y = -0.34 - length / 2;
    this.#marker.position.y = -0.36 - length;
  }

  readonly #named = new Vector3();

  get #onChair(): boolean {
    return this.namedBehind && this.seated;
  }

  #placeName(ease: number): void {
    const { chair, lying } = NAME;
    // Somebody on its back has its name over it: up is along its front then.
    if (this.#pose === POSES.lie) this.#named.set(0, lying.along, lying.above);
    else if (this.#onChair) {
      // Toward the person, whichever way the chair is turned.
      const { y: turned } = this.group.rotation;
      this.#named.set(-Math.sin(turned) * chair.before, chair.height, Math.cos(turned) * chair.before);
    } else this.#named.set(0, this.#pose === POSES.queue ? NAME.queue : NAME.over, 0);
    this.plate.hang(this.#onChair);
    this.plate.place.lerp(this.#named, ease);
    this.plate.sprite.position.copy(this.plate.place);
  }

  #holdPaper(beat: Beat): void {
    this.#showPaper();
    const { height, away, tilt, turn } = PAPER_HELD[this.#pose]?.(beat) ?? CARRIED;
    this.#paper.position.y = height - HIPS;
    this.#paper.position.z = away;
    this.#paper.rotation.x = tilt;
    this.#paper.rotation.z = turn;
  }

  /** Its own paper is put away while somebody directs it, who brings the one of the scene. */
  #showPaper(): void {
    this.#paper.visible = this.#posture === null && (PAPER_HELD[this.#pose] !== undefined || this.#carrying);
  }

  #moveLimbs(beat: Beat, ease: number): void {
    const [left, right] = ARMS[this.#pose](beat);
    const held = this.#carrying && FREE_ARMED.has(this.#pose) ? -1.49 : null;
    const toward = (limb: Object3D | undefined, angle: number): void => { if (limb !== undefined) limb.rotation.x += (angle - limb.rotation.x) * ease; };
    toward(this.#legs[0], this.seated ? -1.45 : -beat.stride);
    toward(this.#legs[1], this.seated ? -1.45 : beat.stride);
    if (this.#posture !== null) return;
    toward(this.#arms[0], held ?? left);
    toward(this.#arms[1], held ?? right);
    const penArm = this.#arms[1];
    if (penArm !== undefined) penArm.rotation.z = PEN[this.#pose]?.(beat) ?? 0;
    toward(this.#torso, LEAN[this.#pose]?.(beat) ?? 0);
  }

  #moveHead(beat: Beat, ease: number): void {
    const shut = hasEyesShut(this.#pose);
    const awake = (beat.time + this.#phase) % 3.8 < 0.11 ? 0.18 : 1.4;
    for (const eye of this.#eyes) eye.scale.y = shut ? 0.14 : awake;
    if (this.#gaze !== null) return;
    const { rotation } = this.#head;
    rotation.x += ((NOD[this.#pose]?.(beat) ?? 0) - rotation.x) * ease;
    rotation.y += ((GAZE[this.#pose]?.(beat) ?? 0) - rotation.y) * ease;
    rotation.z += ((shut ? 0.16 : 0) - rotation.z) * ease;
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

/** The soft shadow right under whoever stands. */
const contactShadow = (): Mesh<PlaneGeometry, MeshBasicMaterial> => {
  const shade = picture(96, (ctx, size) => {
    const r = size / 2;
    const gradient = ctx.createRadialGradient(r, r, 0, r, r, r);
    gradient.addColorStop(0, "rgba(45,23,48,0.47)");
    gradient.addColorStop(1, "rgba(45,23,48,0)");
    ctx.fillStyle = gradient;
    ctx.fillRect(0, 0, size, size);
  });
  const contact = at(new Mesh(new PlaneGeometry(1, 0.66), new MeshBasicMaterial({ map: shade, transparent: true, depthWrite: false })), 0, 0.006, 0);
  contact.rotation.x = -Math.PI / 2;
  return contact;
};

/** The coordinator's cap, put on whoever has the shift. */
const cap = (): Group => {
  const group = new Group();
  group.add(at(post(0.2, 0.26, 0.13, MATERIALS.cap), 0, 0.24, 0), at(block(0.32, 0.03, 0.22, MATERIALS.cap, 0.014), 0, 0.19, 0.26),
    at(post(0.265, 0.27, 0.042, MATERIALS.visor), 0, 0.193, 0), at(block(0.12, 0.078, 0.05, MATERIALS.shell, 0.02), 0, 0.25, 0.229));
  group.visible = false;
  return fuse(group);
};

/** The plate on its chest with its light, and its collar. */
const chest = (): Group => {
  const group = at(new Group(), 0, -HIPS, 0);
  return fuse(group.add(at(block(0.2, 0.13, 0.05, MATERIALS.shell, 0.03), 0, 0.5, 0.21), at(block(0.13, 0.045, 0.02, MATERIALS.visor, 0.01), 0, 0.5, 0.239),
    at(block(0.055, 0.021, 0.012, EYES, 0.006, { emissive: new Color(EYES) }), -0.02, 0.5, 0.252), at(post(0.134, 0.156, 0.09, MATERIALS.visor), 0, 0.762, 0)));
};

const leg = (side: number): Group => {
  const hip = at(new Group(), side * 0.11, 0.24, 0);
  return fuse(hip.add(at(capsule(0.06, 0.1, MATERIALS.metal), 0, -0.13, 0), at(block(0.15, 0.099, 0.21, MATERIALS.visor, 0.046), 0, -0.19, 0.038)));
};

/** An item's paper as it is carried and read, its lines on both sides. */
const paper = (color: string): Group => {
  const group = at(new Group(), 0, CARRIED.height - HIPS, CARRIED.away);
  group.add(block(0.456, 0.42, 0.015, MATERIALS.paper, 0.006));
  for (const side of [-1, 1]) {
    for (const [row, width] of [0.19, 0.35, 0.28, 0.33, 0.22].entries()) {
      group.add(at(block(width, row === 0 ? 0.049 : 0.015, 0.004, row === 0 ? color : MATERIALS.metal), (width - 0.35) * 0.5 * side, 0.137 - row * 0.066, side * 0.009));
    }
  }
  group.visible = false;
  return fuse(group);
};
