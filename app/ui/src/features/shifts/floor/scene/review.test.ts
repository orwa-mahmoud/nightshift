import { Mesh, MeshStandardMaterial, Object3D, Scene, Vector3 } from "three";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Gaze, Posture } from "./figure";
import { Review, REVIEW_PROPS, type ReviewPlayer } from "./review";
import { deskWith, LEAD, MAKER, OTHER, READER, STEP_MS, stepsOf } from "./review.fixture";
import type { ReviewFigure, ReviewScene } from "./review-state";

/** A figure with a head and two arms, which takes the postures it is given. */
class Puppet implements ReviewPlayer {
  readonly body = new Object3D();
  readonly head = new Object3D();
  readonly hands = [new Object3D(), new Object3D()] as const;
  posture: Posture | null = null;
  looks: Gaze | null = null;

  constructor({ at }: ReviewFigure) {
    this.body.position.copy(at);
    this.body.scale.setScalar(1.22);
    this.head.position.y = 0.95;
    this.body.add(this.head);
    this.hands.forEach((hand, index) => {
      const shoulder = new Object3D();
      shoulder.position.set(index === 0 ? -0.27 : 0.27, 0.6, 0);
      hand.position.y = -0.32;
      shoulder.add(hand);
      this.body.add(shoulder);
    });
  }

  pose(posture: Posture | null): void {
    this.posture = posture;
    this.hands.forEach((hand, index) => { hand.parent?.rotation.set(posture?.arms[index]?.raise ?? 0, 0, posture?.arms[index]?.out ?? 0); });
  }

  gaze(gaze: Gaze | null): void {
    this.looks = gaze;
    this.head.rotation.set(gaze?.nod ?? 0, gaze?.turn ?? 0, gaze?.tilt ?? 0);
  }
}

const roomWith = () => {
  const room = new Scene();
  const players = new Map([LEAD, MAKER, OTHER, READER].map((figure) => [figure.id, new Puppet(figure)]));
  room.add(...[...players.values()].map((player) => player.body));
  const review = new Review();
  room.add(review.group);
  const player = (id: string): Puppet => {
    const found = players.get(id);
    if (found === undefined) throw new Error(`no player ${id}`);
    return found;
  };
  return { room, players, review, player };
};

const isMesh = (node: Object3D): node is Mesh => node instanceof Mesh;
const within = (node: Object3D | null | undefined, ancestor: Object3D): boolean => node !== null && node !== undefined && (node === ancestor || within(node.parent, ancestor));
/** Everything in the room: what it is, whether it shows, and where it is in the world. */
const pictureOf = (room: Scene): readonly unknown[] => {
  room.updateMatrixWorld(true);
  const seen: unknown[] = [];
  room.traverseVisible((node) => { if (node instanceof Mesh) seen.push([node.parent?.name, node.matrixWorld.elements.map((value) => Math.round(value * 1e6) / 1e6 + 0)]); });
  return seen.map((entry) => JSON.stringify(entry)).sort();
};
const shows = (room: Scene, name: string): boolean => {
  let found = false;
  room.traverseVisible((node) => { found ||= node.name === name; });
  return found;
};

const STEPS = stepsOf(["finished", "maker"], ["asked", "reader"], ["findings", "serious"], ["changesRequested"], ["fixStarted", "other"], ["fixed", "other"], ["askedAgain", "reader"], ["approved"], ["mergeFailed"], ["integrated"]);
const sceneAt = (step: number, seconds: number, more?: Partial<ReviewScene>) => deskWith(STEPS, step * STEP_MS + seconds * 1000, more);

describe("the review drawn at a desk", () => {
  let stage: ReturnType<typeof roomWith>;
  beforeEach(() => { stage = roomWith(); });

  it("puts each thing in the hand or on the head of whoever uses it", () => {
    const { room, players, review, player } = stage;
    const find = (name: string) => room.getObjectByName(name);
    review.show(sceneAt(2, 3), players);
    expect(within(find(REVIEW_PROPS.glasses), player("reader").head)).toBe(true);
    review.show(sceneAt(3, 0.5), players);
    expect(within(find(REVIEW_PROPS.pen), player("reader").hands[1])).toBe(true);
    review.show(sceneAt(4, 5), players);
    expect(within(find(REVIEW_PROPS.paper), player("maker").hands[0])).toBe(true);
    expect(find(REVIEW_PROPS.pen)).toBeUndefined();
    review.show(sceneAt(8, 0.5), players);
    expect(within(find(REVIEW_PROPS.stamp), player("reader").hands[1])).toBe(true);
    review.show(sceneAt(10, 5), players);
    expect(within(find(REVIEW_PROPS.paper), player("lead").hands[0])).toBe(true);
  });

  it("points the pen's arm and the head at the paper, wherever the figure sits", () => {
    const { review, players, player } = stage;
    const scene = sceneAt(3, 0.9, { still: true });
    for (const turn of [0, 0.6, -0.6]) {
      const reader = player("reader");
      reader.body.rotation.y = turn;
      review.show(scene, players);
      reader.body.updateMatrixWorld(true);
      const [, hand] = reader.hands;
      const shoulder = (hand.parent ?? hand).getWorldPosition(new Vector3());
      const along = hand.getWorldPosition(new Vector3()).sub(shoulder).normalize();
      const wanted = new Vector3().copy(scene.paper.at).sub(shoulder).normalize();
      expect(along.dot(wanted)).toBeCloseTo(1, 5);
    }
    expect(player("reader").looks?.nod).toBeGreaterThan(0);
  });

  it("shows a failed merge over a stamped paper that nobody collected, and the notes only until the fix", () => {
    const { room, players, review } = stage;
    review.show(sceneAt(5, 5), players);
    expect([shows(room, REVIEW_PROPS.notes), shows(room, REVIEW_PROPS.approval)]).toEqual([true, false]);
    review.show(sceneAt(6, 5), players);
    expect(shows(room, REVIEW_PROPS.notes)).toBe(false);
    review.show(sceneAt(9, 5), players);
    expect([shows(room, REVIEW_PROPS.approval), shows(room, REVIEW_PROPS.failed)]).toEqual([true, true]);
    expect(within(room.getObjectByName(REVIEW_PROPS.paper), review.group)).toBe(true);
    review.show(sceneAt(10, 5), players);
    expect(shows(room, REVIEW_PROPS.failed)).toBe(false);
  });

  it("gives the same picture at an instant whether it was played to, sought back to or opened on", () => {
    const instants = STEPS.flatMap((_, index) => [0.2, 0.7, 1.4, 6].map((seconds) => sceneAt(index + 1, seconds)));
    const forward = instants.map((scene) => {
      stage.review.show(scene, stage.players);
      return pictureOf(stage.room);
    });
    for (const [index, scene] of [...instants.entries()].reverse()) {
      stage.review.show(scene, stage.players);
      expect(pictureOf(stage.room)).toEqual(forward[index]);
      const fresh = roomWith();
      fresh.review.show(scene, fresh.players);
      expect(pictureOf(fresh.room)).toEqual(forward[index]);
    }
  });

  it("keeps two desks apart", () => {
    const { room, players, review } = stage;
    const beside = roomWith();
    review.show(sceneAt(8, 5), players);
    const before = pictureOf(room);
    beside.review.show(sceneAt(4, 5), beside.players);
    beside.review.dispose();
    expect(pictureOf(room)).toEqual(before);
  });

  it("lets a figure go once it has no part left", () => {
    const { players, review, player } = stage;
    review.show(sceneAt(2, 3), players);
    expect(player("reader").posture).not.toBeNull();
    review.show(deskWith(stepsOf(["finished", "maker"], ["asked", "reader"], ["ended"]), 3 * STEP_MS + 5000), players);
    expect([player("reader").posture, player("reader").looks, player("maker").posture]).toEqual([null, null, null]);
  });

  it("frees every mesh it made and takes all of it out of the figures' hands", () => {
    const { room, players, review, player } = stage;
    const made = new Set<Mesh>();
    for (const index of STEPS.keys()) {
      for (const seconds of [0.1, 0.5, 5]) {
        review.show(sceneAt(index + 1, seconds), players);
        room.traverse((node) => { if (isMesh(node)) made.add(node); });
      }
    }
    const freed = vi.fn();
    for (const { geometry, material } of made) {
      geometry.addEventListener("dispose", freed);
      if (material instanceof MeshStandardMaterial) material.addEventListener("dispose", freed);
    }
    review.show(sceneAt(8, 5), players);
    review.dispose();
    expect(made.size).toBeGreaterThan(0);
    expect(freed).toHaveBeenCalledTimes(made.size * 2);
    let left = 0;
    room.traverse((node) => { if (node instanceof Mesh) left += 1; });
    expect([left, within(review.group, room), player("reader").posture]).toEqual([0, false, null]);
  });
});
