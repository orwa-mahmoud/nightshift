import { Vector3 } from "three";
import type { DeskSeat } from "../seating";
import type { Actor } from "../stage";
import type { Bench } from "./bench";
import type { Board } from "./board";
import type { Spot } from "./errands";
import { AISLE, BENCH_AT, type RoomSize } from "./layout";
import { type ChairSpot, type DeskPlaces, SITS } from "./plan";
import { type Pose, POSES } from "./poses";
import { WALL_AT } from "./room";

/** How far before the wall somebody stands to reach a paper. */
const AT_BOARD = 0.85;
export const FACING_PERSON = 0;
export const FACING_WALL = Math.PI;

/** What a room is measured by. */
export interface Furnished {
  readonly size: RoomSize;
  readonly places: DeskPlaces;
  /** The middle of the bench, along the wall. */
  readonly benchX: number;
  /** Null until there is a shift to show. */
  readonly bench: Pick<Bench, "along"> | null;
  readonly board: Pick<Board, "placeOf" | "parkingPoint"> | null;
}

/** Where everybody sits, stands and walks in one room. */
export class Spots {
  /** The place each desk stands in. */
  readonly #placed = new Map<string, number>();

  constructor(private readonly room: Furnished) {}

  /** A desk stands in a place from now on. */
  put(deskId: string, place: number): void {
    this.#placed.set(deskId, place);
  }

  /** A desk is no longer in the room. */
  forget(deskId: string): void {
    this.#placed.delete(deskId);
  }

  chairAt(seat: DeskSeat): ChairSpot {
    return this.room.places.chair(this.#placeOf(seat.deskId), seat);
  }

  seatAt(seat: DeskSeat): Vector3 {
    const { x, z } = this.chairAt(seat);
    return new Vector3(x, SITS, z);
  }

  /** Behind a chair, on the way along its row. */
  behindSeat(seat: DeskSeat): Vector3 {
    const { x, z } = this.room.places.behind(this.#placeOf(seat.deskId), seat);
    return new Vector3(x, 0, z);
  }

  benchAt(place: number): Vector3 {
    return new Vector3(this.room.benchX + (this.room.bench?.along(place) ?? 0), SITS, -this.room.size.depth / 2 + BENCH_AT + 0.05);
  }

  /** Where an item's paper is reached from. */
  atBoard(itemId: string): Vector3 {
    const paper = this.room.board?.placeOf(itemId) ?? new Vector3();
    return new Vector3(paper.x - 0.25, 0, -this.room.size.depth / 2 + WALL_AT + AT_BOARD);
  }

  /** Where the decisions board is reached from, at the distance anyone stands from the wall. */
  atParking(): Vector3 {
    const board = this.room.board?.parkingPoint() ?? new Vector3();
    return new Vector3(board.x + 0.34, 0, board.z + 0.93);
  }

  /** In the aisle, across from a chair. */
  inAisle(seat: DeskSeat): Vector3 {
    return new Vector3(this.behindSeat(seat).x, 0, this.#aisle);
  }

  /** Where desks come into the room and leave it. */
  get door(): Vector3 {
    return new Vector3(this.room.size.width / 2 - 0.6, 0, this.#aisle);
  }

  /** The way between two places, round the desks and not through them. */
  way(from: Vector3, to: Vector3): readonly Vector3[] {
    return this.room.places.way(from, to).map(({ x, z }) => new Vector3(x, 0, z));
  }

  /** Where a figure is at a moment, and what it does there: a reviewer reads its paper, everyone else at work types. */
  of(actor: Actor, benchPlace: number): Spot {
    let pose: Pose = actor.reads ? POSES.read : POSES.type;
    if (actor.waits) pose = POSES.wait;
    if (actor.asleep) pose = POSES.sleep;
    const { seat } = actor;
    return { at: seat === null ? this.benchAt(benchPlace) : this.seatAt(seat), facing: seat === null ? FACING_PERSON : this.chairAt(seat).facing, pose, holds: pose === POSES.read };
  }

  get #aisle(): number {
    return -this.room.size.depth / 2 + AISLE;
  }

  /** The place a desk stands in, or stood in until a moment ago. */
  #placeOf(deskId: string): number {
    return this.#placed.get(deskId) ?? 0;
  }
}
