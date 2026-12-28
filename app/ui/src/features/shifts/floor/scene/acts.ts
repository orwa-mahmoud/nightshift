import { Vector3 } from "three";
import { LEAVE_REASONS, type LeaveReason } from "@contracts/timeline";
import type { Figure } from "../cast";
import { type DeskSeat, SIDES, type StandingDesk } from "../seating";
import type { Actor, Departure } from "../stage";
import { sameChair, type Trip } from "./changes";
import { Crew } from "./crew";
import type { Crews } from "./crews";
import type { Desk } from "./desk";
import type { Errands } from "./errands";
import { type DeskPlaces, SITS } from "./plan";
import { type Pose, POSES } from "./poses";
import type { Robot } from "./robot";
import { FACING_WALL, type Spots } from "./spots";

/** Closer than this, a figure is already where it is going. */
const THERE = 0.05;

/** How long each beat lasts, in seconds of an ordinary walk: long enough to be seen and read. */
const BEATS = {
  /** Taking a paper from a desk. */
  hand: 0.45,
  /** The coordinator stamps an item it closes, at its desk, before it hangs it up. */
  stamp: 0.8,
  /** Pinning a decision's note on the decisions board. */
  write: 1.1,
} as const;

/** How somebody looks when it leaves its item, by why: how its last moments at the desk go, and how long they take. */
const LEAVING: Readonly<Record<Exclude<LeaveReason, typeof LEAVE_REASONS.takenOff>, readonly { readonly pose: Pose; readonly seconds: number }[]>> = {
  // Out of energy: it slows down, then goes limp.
  [LEAVE_REASONS.outOfUsage]: [{ pose: POSES.weary, seconds: 1.6 }],
  // Locked out: it throws up its hands before it gives in.
  [LEAVE_REASONS.signedOut]: [{ pose: POSES.lost, seconds: 1.3 }],
  // Sudden.
  [LEAVE_REASONS.crashed]: [],
  [LEAVE_REASONS.stuck]: [{ pose: POSES.lost, seconds: 0.8 }, { pose: POSES.weary, seconds: 0.9 }],
};
/** How long somebody carried off rests before it comes back to the bench. */
const REST = 1.2;

/** One figure and what it has to do. */
export interface Player {
  readonly figure: Figure;
  readonly robot: Robot;
  readonly errands: Errands;
  /** Its place on the bench. */
  readonly place: number;
  /** Where its errands leave it, so the next one starts there. */
  where: Vector3;
  /** The chair it sits on now; null while it is on its way or on the bench. */
  sits: DeskSeat | null;
  /** When it was seen to sit down there, in the shift's time; null when a jump put it there. */
  satAt: number | null;
}

/** Decisions one figure brings to the decisions board, and where it stands to pin them. */
export interface Notes {
  readonly decisionIds: readonly string[];
  readonly at: Vector3;
}

/** Everything one figure has to act out for a change. */
export interface Cue {
  readonly trip: Trip;
  readonly notes: Notes | undefined;
  /** It left its item before it was done. */
  readonly departure: Departure | undefined;
  /** The desk it rolls in: the one it is first to sit down at. */
  readonly rolls: StandingDesk | undefined;
}

/** What changes on the floor when a figure gets there. */
export interface Floor {
  readonly spots: Spots;
  readonly places: DeskPlaces;
  readonly crews: Crews;
  desk(deskId: string): Desk | undefined;
  /** Sits a figure on a chair, or has it get up from the one it has. */
  take(player: Player, seat: DeskSeat | null): void;
  /** Lays a desk's item on it as it stands now. */
  lay(deskId: string): void;
  /** The paper somebody was bringing is at its desk. */
  brought(itemId: string): void;
  /** Draws an item's paper on the board as it stands now. */
  hang(itemId: string): void;
  /** An item's paper is back on the board. */
  close(itemId: string): void;
  /** A decision's note is on the board. */
  pin(decisionId: string): void;
  /** What somebody says as it leaves its item. */
  leaves(reason: LeaveReason): string | null;
}

/** What the figures of one room act out: everything a figure does on its way from one moment of the shift to the next. */
export class Acts {
  constructor(private readonly floor: Floor) {}

  /**
   * What a figure does about a change: stamps and hangs up the papers it closes, gets up from its
   * chair, rolls a new desk in, fetches the item's paper, pins up the decisions it parked, and sits
   * down where it belongs now.
   */
  act(player: Player, was: Actor, now: Actor, { trip, notes, departure, rolls }: Cue): void {
    if (departure !== undefined) {
      this.#dropOut(player, departure, was.seat !== null);
      if (now.seat === null) {
        player.errands.settle(this.floor.spots.of(now, player.place));
        return;
      }
    }
    const moves = departure !== undefined || !sameChair(was.seat, now.seat);
    if (!moves && trip.hang.length === 0 && trip.take.length === 0 && notes === undefined) {
      this.#stay(player, was, now);
      return;
    }
    for (const itemId of trip.hang) this.#hangUp(player, was, itemId, trip.stamp.includes(itemId));
    if (moves) player.errands.act(POSES.stand, 0.05, () => { this.floor.take(player, null); });
    if (moves && now.seat !== null) this.#waitForCrew(player, now.seat);
    if (rolls !== undefined) this.#rollIn(player, rolls);
    for (const itemId of trip.take) this.#takeDown(player, itemId);
    if (notes !== undefined) this.#pinUp(player, notes);
    this.sitDown(player, now, trip.take);
  }

  /** Goes to its chair or the bench, and lays the papers it `brought` on their desks. */
  sitDown(player: Player, now: Actor, brought: readonly string[]): void {
    const { robot, errands } = player;
    const spot = this.floor.spots.of(now, player.place);
    const walks = player.where.distanceTo(spot.at) >= THERE;
    this.#go(player, spot.at);
    errands.act(walks ? POSES.stand : spot.pose, walks ? 0.05 : 0, () => {
      robot.carry(false);
      this.floor.take(player, now.seat);
      for (const itemId of brought) this.floor.brought(itemId);
    });
    errands.settle(spot);
  }

  /** Walks a figure the way round the desks to a place, pushing a desk when one is given; a figure already there stays put. */
  #go(player: Player, to: Vector3, desk: Desk | null = null): void {
    if (desk === null && player.where.distanceTo(to) < THERE) return;
    player.errands.walk(this.floor.spots.way(player.where, to), desk);
    player.where = to;
  }

  /** It has nothing to fetch or bring: it takes the pose of the moment. */
  #stay(player: Player, was: Actor, now: Actor): void {
    if (was.asleep !== now.asleep || was.reads !== now.reads || was.waits !== now.waits || player.errands.busy) player.errands.settle(this.floor.spots.of(now, player.place));
  }

  /** Takes an item's paper from its desk and hangs it back on the board, stamped first when the coordinator closes it there. */
  #hangUp(player: Player, was: Actor, itemId: string, stamps: boolean): void {
    const { spots } = this.floor;
    const { robot, errands } = player;
    const { seat } = was;
    if (seat?.deskId === itemId) {
      if (stamps && player.where.distanceTo(spots.seatAt(seat)) < THERE) errands.act(POSES.stamp, BEATS.stamp, () => undefined, spots.chairAt(seat).facing);
    } else if (this.floor.desk(itemId) !== undefined) {
      this.#go(player, spots.behindSeat({ deskId: itemId, side: SIDES.near, index: 0, since: 0 }));
      errands.act(POSES.reach, BEATS.hand, () => undefined, FACING_WALL);
    }
    errands.act(POSES.stand, 0.1, () => {
      robot.carry(true);
      this.floor.lay(itemId);
    });
    this.#go(player, spots.atBoard(itemId));
    errands.act(POSES.reach, 0.55, () => {
      robot.carry(false);
      this.floor.close(itemId);
    }, FACING_WALL);
  }

  /** Rolls a desk in through the door to its place. */
  #rollIn(player: Player, standing: StandingDesk): void {
    const { door } = this.floor.spots;
    const desk = this.floor.desk(standing.id);
    if (desk === undefined) return;
    this.#go(player, door);
    player.errands.act(POSES.stand, 0.1, () => {
      desk.push(door.x - 1, door.z, -Math.PI / 2);
      desk.bring(true);
    });
    const { x, z } = this.floor.places.at(standing.place);
    const seat = this.floor.places.chair(standing.place, { side: SIDES.near, index: 0 });
    this.#go(player, new Vector3(seat.x, SITS, seat.z), desk);
    player.errands.act(POSES.stand, 0.15, () => { desk.place(x, z); });
  }

  /** Stays in the aisle while a stretcher still carries somebody off from the desk. */
  #waitForCrew(player: Player, seat: DeskSeat): void {
    const { crews, spots } = this.floor;
    const cleared = (): boolean => crews.cleared(seat.deskId);
    if (cleared()) return;
    this.#go(player, spots.inAisle(seat));
    player.errands.wait({ pose: POSES.stand, until: cleared, longest: crews.longest });
  }

  /** Takes a paper from the board. */
  #takeDown(player: Player, itemId: string): void {
    this.#go(player, this.floor.spots.atBoard(itemId));
    player.errands.act(POSES.reach, 0.5, () => {
      player.robot.carry(true);
      this.floor.hang(itemId);
    }, FACING_WALL);
  }

  /** Walks to the decisions board and pins each decision's note up, one after another. */
  #pinUp(player: Player, { decisionIds, at }: Notes): void {
    this.#go(player, at);
    for (const decisionId of decisionIds) {
      player.errands.act(POSES.write, BEATS.write * 0.38, () => { this.floor.pin(decisionId); }, FACING_WALL);
      player.errands.act(POSES.write, BEATS.write * 0.62, () => undefined, FACING_WALL);
    }
  }

  /**
   * Somebody leaves its item before it is done. Taken off by the person, it gets up and walks to the
   * bench. Otherwise it is unwell and is carried off, and comes back to the bench once it has rested.
   * The paper stays on the item's desk either way. One that joined and left within one change was not
   * `seated` yet: it comes to its chair first.
   */
  #dropOut(player: Player, { reason, chair, itemId }: Departure, seated: boolean): void {
    if (this.floor.desk(itemId) === undefined) return;
    const { spots } = this.floor;
    const { robot, errands } = player;
    const seat: DeskSeat = { ...chair, deskId: itemId, since: 0 };
    const { facing } = spots.chairAt(seat);
    if (!seated) {
      this.#go(player, spots.seatAt(seat));
      errands.act(POSES.type, 0.6, () => { this.floor.take(player, seat); }, facing);
    }
    const word = this.floor.leaves(reason);
    errands.act(POSES.wait, 0.1, () => { robot.say(word); }, facing);
    if (reason === LEAVE_REASONS.takenOff) errands.act(POSES.stand, 0.5, () => { this.floor.take(player, null); });
    else this.#carriedOff(player, seat, reason);
    this.#go(player, spots.benchAt(player.place));
    errands.act(POSES.stand, 0.2, () => { robot.say(null); });
  }

  /** It shows in its last moments why it is unwell, goes limp, and leaves on a stretcher; then it is at the door again, its head in a bandage after a crash. */
  #carriedOff(player: Player, seat: DeskSeat, reason: keyof typeof LEAVING): void {
    const { crews, spots } = this.floor;
    const { robot, errands } = player;
    const { door } = spots;
    const { facing } = spots.chairAt(seat);
    for (const { pose, seconds } of LEAVING[reason]) errands.act(pose, seconds, () => undefined, facing);
    const crew = crews.ready(robot, seat.deskId, [door, ...spots.way(door, spots.behindSeat(seat))]);
    errands.act(POSES.slump, 0.1, () => {
      this.floor.take(player, null);
      crew.call();
    }, facing);
    errands.wait({ pose: POSES.slump, facing, until: () => crew.here, longest: crew.comesWithin });
    errands.wait({ pose: POSES.lie, until: () => crew.gone, longest: Crew.leavesWithin });
    errands.act(POSES.lie, REST, () => {
      robot.group.rotation.set(0, 0, 0, "XYZ");
      robot.group.position.copy(door);
      if (reason === LEAVE_REASONS.crashed) robot.wearBandage(true);
      robot.enter();
    });
    player.where = door;
  }
}
