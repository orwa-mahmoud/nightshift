import { Vector3 } from "three";

/** One paper a helper brings back to the desk of whoever takes it over. */
export interface Delivery {
  readonly from: string;
  readonly to: string;
  readonly itemId: string;
}

/**
 * Papers brought to one desk while the ones before are still on the way. The bringers line up and
 * step forward one at a time; each hands its paper over and stays until it has been read, and only
 * then is the next one's turn. Once it is ended, nobody waits on it any more.
 */
export class HandIn {
  readonly #deliveries: Delivery[] = [];
  readonly #handed = new Set<Delivery>();
  readonly #read = new Set<Delivery>();
  #ended = false;

  constructor(readonly to: string) {}

  get deliveries(): readonly Delivery[] {
    return this.#deliveries;
  }

  /** Joins the end of the line. */
  join(delivery: Delivery): void {
    this.#deliveries.push(delivery);
  }

  /** Where it waits: 0 at the head, else the place behind it, counted from the head. No two still waiting share one. */
  placeOf(delivery: Delivery): number {
    return this.#deliveries.indexOf(delivery);
  }

  /** Whether everyone before it in the line has been read, so it may step forward. */
  isTurn(delivery: Delivery): boolean {
    return this.#ended || this.#deliveries.slice(0, Math.max(0, this.#deliveries.indexOf(delivery))).every((before) => this.#read.has(before));
  }

  hand(delivery: Delivery): void {
    this.#handed.add(delivery);
  }

  isHanded(delivery: Delivery): boolean {
    return this.#ended || this.#handed.has(delivery);
  }

  read(delivery: Delivery): void {
    this.#read.add(delivery);
  }

  isRead(delivery: Delivery): boolean {
    return this.#ended || this.#read.has(delivery);
  }

  /** The items brought that the desk has not read yet, so it does not show them before it has them. */
  get unread(): readonly string[] {
    return this.#ended ? [] : this.#deliveries.filter((delivery) => !this.#read.has(delivery)).map((delivery) => delivery.itemId);
  }

  get done(): boolean {
    return this.#ended || this.#deliveries.every((delivery) => this.#read.has(delivery));
  }

  end(): void {
    this.#ended = true;
  }
}

/**
 * Puts each delivery at the end of the line at its desk: the line still going there, or a new one.
 * Gives the lines still going, and the line each desk has.
 */
export const lineUp = (going: readonly HandIn[], deliveries: readonly Delivery[]): { readonly lines: readonly HandIn[]; readonly at: ReadonlyMap<string, HandIn> } => {
  const lines = going.filter((line) => !line.done);
  const at = new Map<string, HandIn>();
  for (const delivery of deliveries) {
    let line = at.get(delivery.to) ?? lines.find((candidate) => candidate.to === delivery.to);
    if (line === undefined) {
      line = new HandIn(delivery.to);
      lines.push(line);
    }
    line.join(delivery);
    at.set(delivery.to, line);
  }
  return { lines, at };
};

/** The heading that looks from one place to another, as a figure's turn about the vertical. */
export const facingTo = (from: Vector3, to: Vector3): number => Math.atan2(to.x - from.x, to.z - from.z);

/** How far apart two figures stand in a line or side by side. */
export const STANDING_GAP = 0.85;
/** How far back from the head of the line the first one waiting stands. */
const FIRST_BACK = 0.35;
/** How far the end of a long line stands from the middle of the aisle, toward the back wall. */
const OFF_AISLE = 0.6;

/** A place to wait in a line: where to stand, where to step to it from, and the way on to the head once it is its turn. */
export interface Place {
  readonly at: Vector3;
  /** The point on the walkway beside it. */
  readonly approach: Vector3;
  /** From there to the head, past places already left. */
  readonly onward: readonly Vector3[];
}

/** Where a line forms: its head, the walkway beside it, the side it stands on, and the aisle. */
export interface LineGround {
  readonly head: Vector3;
  /** The x of the walkway along the line. */
  readonly path: number;
  /** The x the line stands on, off the walkway. */
  readonly side: number;
  /** The z of the aisle the walkway joins. */
  readonly aisle: number;
}

/**
 * Places for `count` figures waiting behind the head of a line. They stand off the walkway, back
 * toward the aisle, and a line too long for that goes on along the aisle on its far side, so no two
 * stand in one place and nobody walks through somebody waiting.
 */
export const lineOf = ({ head, path, side, aisle }: LineGround, count: number): readonly Place[] =>
  Array.from({ length: count }, (_, index): Place => {
    const z = head.z - FIRST_BACK - index * STANDING_GAP;
    if (z >= aisle + STANDING_GAP / 2) {
      const approach = new Vector3(path, 0, z);
      return { at: new Vector3(side, 0, z), approach, onward: [approach, head.clone()] };
    }
    const along = Math.floor((aisle + STANDING_GAP / 2 - z) / STANDING_GAP);
    const x = side + (along + 1) * STANDING_GAP;
    const approach = new Vector3(x, 0, aisle);
    return { at: new Vector3(x, 0, aisle - OFF_AISLE), approach, onward: [approach, new Vector3(path, 0, aisle), new Vector3(path, 0, head.z), head.clone()] };
  });

/** Places for `count` figures side by side, centred on one, each `STANDING_GAP` from the next. */
export const sideBySide = (middle: Vector3, count: number): readonly Vector3[] =>
  Array.from({ length: count }, (_, index) => new Vector3(middle.x + (index - (count - 1) / 2) * STANDING_GAP, 0, middle.z));
