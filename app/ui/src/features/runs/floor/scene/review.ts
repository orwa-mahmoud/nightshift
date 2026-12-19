import { Euler, Group, MathUtils, Mesh, MeshStandardMaterial, type Object3D, Quaternion, TorusGeometry, Vector3 } from "three";
import { MATERIALS } from "./palette";
import { momentOf, type PaperSpot, type ReviewAct, type ReviewAction, type ReviewLook, type ReviewMoment, type ReviewScene, type ReviewSign, STAMP_TOUCHES } from "./review-state";
import { at, block, capsule, post } from "./shapes";

const RED = "#e5484d";
/** How far an arm hangs forward at rest on a seat. */
const ARM_AT_REST = -0.5;
const HOLDING = -1.3;

/** How an arm hangs from its shoulder: raised about the side axis, then swung out about the front one. Straight down is 0, 0. */
export interface Swing {
  readonly raise: number;
  readonly out: number;
}
/** The upper body of a seated figure; its legs stay as its seat has them. */
export interface Posture {
  /** The left arm, then the right. */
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
 * One figure a review can direct. Whoever owns the figure implements this, and keeps its seat, its legs and
 * its place. A posture or gaze is taken at once when the clock jumps, and may be eased into while it plays.
 */
export interface ReviewPlayer {
  /** What glasses are worn on, at the neck, facing along its z. */
  readonly head: Object3D;
  /** The left hand, then the right, each the child of its shoulder. */
  readonly hands: readonly [Object3D, Object3D];
  /** Null gives the figure back to whatever it was doing. */
  pose(posture: Posture | null): void;
  gaze(gaze: Gaze | null): void;
}

/** The names of what a review brings to the desk, as its object tree has them. */
export const REVIEW_PROPS = { paper: "review-paper", notes: "review-notes", approval: "review-approval", glasses: "review-glasses", pen: "review-pen", stamp: "review-stamp", thumb: "review-thumb", failed: "review-failed", ended: "review-ended", cancelled: "review-cancelled" } as const;

const named = (name: string, ...parts: readonly Object3D[]): Group => {
  const group = new Group();
  group.name = name;
  if (parts.length > 0) group.add(...parts);
  return group;
};

const turned = <T extends Object3D>(shape: T, x: number, z: number): T => {
  shape.rotation.set(x, 0, z);
  return shape;
};

/** The red lines of what was found. */
const buildNotes = (): Group => named(REVIEW_PROPS.notes, ...[0.06, -0.04, -0.12].map((y, row) => at(block(0.24 - row * 0.05, 0.022, 0.006, RED, 0.003), -0.04 + row * 0.02, y, 0.013)));

/** A green seal with a tick in it. */
const buildApproval = (): Group =>
  named(REVIEW_PROPS.approval,
    turned(at(post(0.085, 0.085, 0.008, MATERIALS.leaf), 0.1, -0.1, 0.012), Math.PI / 2, 0),
    turned(at(block(0.022, 0.05, 0.008, MATERIALS.shell, 0.003), 0.075, -0.11, 0.02), 0, 0.75),
    turned(at(block(0.022, 0.1, 0.008, MATERIALS.shell, 0.003), 0.115, -0.094, 0.02), 0, -0.75));

const buildPaper = (notes: Group, approval: Group): Group =>
  named(REVIEW_PROPS.paper, block(0.36, 0.42, 0.015, MATERIALS.paper, 0.006),
    ...[0.2, 0.28, 0.24, 0.28].map((width, row) => at(block(width, row === 0 ? 0.04 : 0.014, 0.004, row === 0 ? MATERIALS.ink : MATERIALS.metal), (width - 0.28) / 2, 0.14 - row * 0.07, 0.009)),
    notes, approval);

const buildGlasses = (): Group =>
  named(REVIEW_PROPS.glasses,
    ...[-0.09, 0.09].map((x) => {
      const rim = at(new Mesh(new TorusGeometry(0.068, 0.013, 10, 28), new MeshStandardMaterial({ color: MATERIALS.cap, roughness: 0.4 })), x, 0, 0);
      rim.castShadow = true;
      return rim;
    }),
    block(0.05, 0.016, 0.016, MATERIALS.cap, 0.006),
    ...[-0.17, 0.17].map((x) => at(block(0.03, 0.016, 0.016, MATERIALS.cap, 0.006), x, 0, 0)));

const buildPen = (): Group => named(REVIEW_PROPS.pen, at(post(0.017, 0.017, 0.2, RED), 0, -0.1, 0), at(post(0.017, 0, 0.045, MATERIALS.visor), 0, -0.22, 0));
const buildStamp = (): Group => named(REVIEW_PROPS.stamp, at(post(0.032, 0.047, 0.105, MATERIALS.pot), 0, -0.06, 0), at(block(0.13, 0.05, 0.1, MATERIALS.leaf, 0.01), 0, -0.135, 0));
/** Points up when the arm it is on points forward. */
const buildThumb = (): Group => named(REVIEW_PROPS.thumb, turned(at(capsule(0.03, 0.07, MATERIALS.shell), 0, 0, 0.11), Math.PI / 2, 0));

/** A cross, a pause and a bar: told apart by their shape, not by colour alone. */
const buildSign = (sign: ReviewSign): Group => {
  const bar = (color: string): Object3D => block(0.07, 0.3, 0.05, color, 0.02);
  if (sign === "failed") return named(REVIEW_PROPS.failed, turned(bar(RED), 0, Math.PI / 4), turned(bar(RED), 0, -Math.PI / 4));
  if (sign === "ended") return named(REVIEW_PROPS.ended, at(bar(MATERIALS.metal), -0.07, 0, 0), at(bar(MATERIALS.metal), 0.07, 0, 0));
  return named(REVIEW_PROPS.cancelled, turned(bar(MATERIALS.metal), 0, Math.PI / 2));
};
const SIGN_HEIGHT = 0.42;

/** Where a point of the world lies from a joint, in the frame the joint turns in. */
const fromJoint = (joint: Object3D, point: Vector3): Vector3 => {
  const local = point.clone();
  return (joint.parent === null ? local : joint.parent.worldToLocal(local)).sub(joint.position);
};

/** The swing that points an arm at a place. */
const aimAt = (hand: Object3D, point: Vector3): Swing => {
  const way = fromJoint(hand.parent ?? hand, point).normalize();
  return { raise: Math.atan2(-way.z, -way.y), out: Math.asin(MathUtils.clamp(way.x, -1, 1)) };
};

const gazeAt = (head: Object3D, point: Vector3): Gaze => {
  const way = fromJoint(head, point);
  return { nod: MathUtils.clamp(Math.atan2(-way.y, Math.hypot(way.x, way.z)), -0.4, 0.75), turn: MathUtils.clamp(Math.atan2(way.x, way.z), -1.1, 1.1), tilt: 0 };
};

const REST: Swing = { raise: ARM_AT_REST, out: 0 };
const HOLD: Swing = { raise: HOLDING, out: 0 };
const toward = (from: Swing, to: Swing, share: number): Swing => ({ raise: MathUtils.lerp(from.raise, to.raise, share), out: MathUtils.lerp(from.out, to.out, share) });
const ease = (share: number): number => MathUtils.smoothstep(share, 0, 1);

/** What a posture is worked out from: the act, and the swings that point either arm at the paper's place. */
interface Cue {
  readonly share: number;
  readonly held: number;
  readonly left: Swing;
  readonly right: Swing;
}
const arms = (left: Swing, right: Swing, lean = 0): Posture => ({ arms: [left, right], lean });

const POSTURES: Readonly<Record<ReviewAction, (cue: Cue) => Posture>> = {
  present: ({ share, held, left }) => arms(toward(HOLD, left, share), toward(REST, { raise: -2.85, out: 0.12 + Math.sin(held * 7) * 0.12 }, ease(share))),
  watch: () => arms(REST, REST),
  don: ({ share }) => arms(REST, toward(REST, { raise: -2.35, out: -0.45 }, Math.sin(share * Math.PI))),
  read: ({ left }) => arms(toward(REST, left, 0.6), REST, 0.12),
  point: ({ share, held, right }) => arms(REST, toward(REST, { ...right, raise: right.raise + Math.sin(held * 8) * 0.05 }, ease(share)), 0.1),
  // Arms thrown wide, all in good humour.
  exasperated: ({ held }) => arms({ raise: -2.3 + Math.sin(held * 10) * 0.2, out: -0.55 }, { raise: -2.3 - Math.sin(held * 10) * 0.2, out: 0.55 }),
  scratch: ({ held }) => arms(REST, { raise: -2.75 + Math.sin(held * 11) * 0.1, out: -0.3 }),
  hand: () => arms(HOLD, REST),
  hold: () => arms(HOLD, REST, 0.06),
  fix: ({ held, left, right }) => arms(left, { raise: right.raise + Math.sin(held * 12) * 0.08, out: right.out + Math.sin(held * 5) * 0.08 }, 0.14),
  // Lifted high, then down on the paper when the mark is made.
  stamp: ({ share, right }) => arms(REST, { ...right, raise: right.raise - 0.9 * Math.abs(share - STAMP_TOUCHES) / STAMP_TOUCHES }, 0.1),
  thumbsUp: ({ held }) => arms(REST, { raise: -1.57 + Math.sin(held * 5) * 0.06, out: 0.1 }),
  collect: ({ share }) => arms(toward(REST, HOLD, ease(share)), REST),
  shrug: ({ share }) => {
    const lift = Math.sin(share * Math.PI);
    return arms(toward(REST, { raise: -1.1, out: -0.75 }, lift), toward(REST, { raise: -1.1, out: 0.75 }, lift));
  },
};

/** What a head does on top of where it looks. */
const SWAY: Partial<Readonly<Record<ReviewAction, (cue: Cue) => Gaze>>> = {
  read: ({ held }) => ({ nod: Math.sin(held * 1.3) * 0.05, turn: Math.sin(held * 4) * 0.12, tilt: 0 }),
  exasperated: ({ held }) => ({ nod: 0, turn: Math.sin(held * 9) * 0.25, tilt: 0.1 }),
  scratch: () => ({ nod: 0, turn: 0, tilt: 0.22 }),
  shrug: ({ share }) => ({ nod: 0, turn: 0, tilt: Math.sin(share * Math.PI) * 0.2 }),
};
/** What the right hand has in it. */
const TOOLS: Partial<Readonly<Record<ReviewAction, "pen" | "stamp" | "thumb">>> = { point: "pen", stamp: "stamp", thumbsUp: "thumb" };

/** How a paper sits in the hand of an arm held out: upright over it, its face up to the holder. */
const IN_HAND = { at: new Vector3(0.16, 0.2, 0.06).applyAxisAngle(new Vector3(1, 0, 0), -HOLDING), turn: new Quaternion().setFromEuler(new Euler(0.3 - HOLDING, Math.PI, 0)) } as const;
/** Where glasses sit on a head. */
const ON_NOSE = new Vector3(0, 0.018, 0.305);

interface Placed {
  readonly at: Vector3;
  readonly turn: Quaternion;
}

/**
 * The review at one item's desk: the paper, what is done with it, and what the figures there do. `group`
 * holds world coordinates, so it is added to the scene itself. Nothing is remembered between two calls of
 * `show`, so the clock may jump either way.
 */
export class Review {
  readonly group = named("review");
  readonly #notes = buildNotes();
  readonly #approval = buildApproval();
  readonly #paper = buildPaper(this.#notes, this.#approval);
  readonly #glasses = buildGlasses();
  readonly #tools = { pen: buildPen(), stamp: buildStamp(), thumb: buildThumb() } as const;
  readonly #signs: Readonly<Record<ReviewSign, Group>> = { failed: buildSign("failed"), ended: buildSign("ended"), cancelled: buildSign("cancelled") };
  #directed = new Set<ReviewPlayer>();

  /** Shows one instant, with the figures' own hands and heads where the scene has put them by now. Gives what is shown, for whoever puts it into words. */
  show(scene: ReviewScene, players: ReadonlyMap<string, ReviewPlayer>): ReviewMoment {
    const moment = momentOf(scene);
    const directed = new Set<ReviewPlayer>();
    for (const act of moment.acts) {
      const player = players.get(act.id);
      if (player === undefined) continue;
      this.#direct(player, act, scene, players);
      directed.add(player);
    }
    for (const player of this.#directed) if (!directed.has(player)) this.#release(player);
    this.#directed = directed;
    this.#holdTools(moment, players);
    this.#wearGlasses(moment, players);
    this.#putPaper(moment, scene, players);
    for (const [sign, mark] of Object.entries(this.#signs)) {
      if (sign === moment.sign) {
        const { x, y, z } = scene.paper.at;
        this.group.add(at(mark, x, y + SIGN_HEIGHT, z));
      } else mark.removeFromParent();
    }
    return moment;
  }

  #direct(player: ReviewPlayer, { action, share, held, look }: ReviewAct, scene: ReviewScene, players: ReadonlyMap<string, ReviewPlayer>): void {
    const paper = new Vector3().copy(scene.paper.at);
    const [left, right] = player.hands;
    const cue: Cue = { share, held, left: aimAt(left, paper), right: aimAt(right, paper) };
    player.pose(POSTURES[action](cue));
    const gaze = gazeAt(player.head, this.#target(look, paper, scene, players));
    const sway = SWAY[action]?.(cue);
    player.gaze(sway === undefined ? gaze : { nod: gaze.nod + sway.nod, turn: gaze.turn + sway.turn, tilt: gaze.tilt + sway.tilt });
  }

  /** The face of whoever is looked at, or its seat when nobody is drawn there. */
  #target(look: ReviewLook, paper: Vector3, scene: ReviewScene, players: ReadonlyMap<string, ReviewPlayer>): Vector3 {
    if ("paper" in look) return paper;
    const head = players.get(look.figure)?.head;
    if (head !== undefined) return head.getWorldPosition(new Vector3());
    const seat = scene.figures.find(({ id }) => id === look.figure)?.at;
    return seat === undefined ? paper : new Vector3(seat.x, paper.y, seat.z);
  }

  #release(player: ReviewPlayer): void {
    player.pose(null);
    player.gaze(null);
  }

  #holdTools({ acts }: ReviewMoment, players: ReadonlyMap<string, ReviewPlayer>): void {
    for (const tool of Object.values(this.#tools)) tool.removeFromParent();
    for (const { id, action } of acts) {
      const tool = TOOLS[action];
      if (tool !== undefined) players.get(id)?.hands[1].add(this.#tools[tool]);
    }
  }

  #wearGlasses({ glasses }: ReviewMoment, players: ReadonlyMap<string, ReviewPlayer>): void {
    const player = glasses === null ? undefined : players.get(glasses.id);
    if (glasses === null || player === undefined) {
      this.#glasses.removeFromParent();
      return;
    }
    // The hand is at the face halfway through, and leaves the glasses there.
    const worn = glasses.share >= 0.5;
    (worn ? player.head : player.hands[1]).add(this.#glasses);
    if (worn) this.#glasses.position.copy(ON_NOSE);
    else at(this.#glasses, 0, -0.08, 0);
  }

  #putPaper({ paper, noted, stamped }: ReviewMoment, scene: ReviewScene, players: ReadonlyMap<string, ReviewPlayer>): void {
    this.#notes.visible = noted;
    this.#approval.visible = stamped;
    if (paper === null) {
      this.#paper.removeFromParent();
      return;
    }
    const holder = paper.share >= 1 && paper.to.on === "hand" ? players.get(paper.to.id)?.hands[0] : undefined;
    if (holder !== undefined) {
      // In the hand itself, so it goes wherever the hand does, and as large as it was on the desk.
      holder.add(this.#paper);
      this.#paper.position.copy(IN_HAND.at);
      this.#paper.quaternion.copy(IN_HAND.turn);
      this.#paper.scale.setScalar(1 / holder.getWorldScale(new Vector3()).x);
      return;
    }
    const [from, to, share] = [this.#placeOf(paper.from, scene, players), this.#placeOf(paper.to, scene, players), ease(paper.share)];
    this.group.add(this.#paper);
    this.#paper.position.lerpVectors(from.at, to.at, share);
    this.#paper.quaternion.slerpQuaternions(from.turn, to.turn, share);
    this.#paper.scale.setScalar(1);
  }

  #placeOf(spot: PaperSpot, { paper }: ReviewScene, players: ReadonlyMap<string, ReviewPlayer>): Placed {
    const hand = spot.on === "hand" ? players.get(spot.id)?.hands[0] : undefined;
    if (hand !== undefined) return { at: hand.localToWorld(IN_HAND.at.clone()), turn: hand.getWorldQuaternion(new Quaternion()).multiply(IN_HAND.turn) };
    return { at: new Vector3().copy(paper.at), turn: new Quaternion().setFromEuler(new Euler(-Math.PI / 2, paper.turn, 0, "YXZ")) };
  }

  /** Gives every figure back, takes everything it brought out of their hands and off the desk, and frees it. */
  dispose(): void {
    for (const player of this.#directed) this.#release(player);
    this.#directed.clear();
    for (const prop of [this.#paper, this.#glasses, ...Object.values(this.#tools), ...Object.values(this.#signs)]) {
      prop.removeFromParent();
      prop.traverse((node) => {
        if (!(node instanceof Mesh)) return;
        const { geometry, material } = node as Mesh<TorusGeometry, MeshStandardMaterial>;
        geometry.dispose();
        material.dispose();
      });
    }
    this.group.removeFromParent();
  }
}
