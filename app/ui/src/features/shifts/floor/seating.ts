import { COORDINATOR, type FloorWorker, HELPER, IN_HAND, type LiveFloor, READING_ROLES, watchFloor, WORKER_STATES, WORKING_ROLES, type WorkerRole } from "./replay";
import { AGENT_ROLES } from "@contracts/shifts";
import type { NightEvent } from "../night";

/** The sides of a desk: whoever makes the work sits at the near one, whoever reads it across from them. */
export const SIDES = { near: "near", far: "far" } as const;
export type Side = (typeof SIDES)[keyof typeof SIDES];

/** A chair at a desk, counted from 0 along its side. */
export interface Chair {
  readonly side: Side;
  readonly index: number;
}

/** Somebody's chair, and since when it has sat there without a break, in milliseconds of the shift. */
export interface DeskSeat extends Chair {
  readonly deskId: string;
  readonly since: number;
}

/** How many chairs a desk has on each side. */
export interface DeskSize {
  readonly near: number;
  readonly far: number;
}

/** A place of the floor, as large as the largest desk that stood in it. */
export interface PlaceSize extends DeskSize {
  /** Candidates were made or judged at it, so a board stands behind it. */
  readonly contested: boolean;
}

/** A desk on the floor: the one everybody on an item shares, or the coordinator's own. */
export interface StandingDesk extends DeskSize {
  readonly id: string;
  /** Null for the coordinator's own desk. */
  readonly itemId: string | null;
  /** Which of the floor's places it stands in. */
  readonly place: number;
  /** Whose each chair is, by worker: a agent's stays its own while it is away, for it or its replacement. */
  readonly chairs: ReadonlyMap<string, Chair>;
}

/** Who sits where at one moment. */
interface Seating {
  readonly desks: readonly StandingDesk[];
  readonly seats: ReadonlyMap<string, DeskSeat>;
}

/** The seating of a shift, at each moment that changed it. */
export interface SeatingHistory {
  readonly moments: readonly { readonly at: number; readonly seating: Seating }[];
  /** The most chairs that stood at each place of the floor at once, so the room has space for them. */
  readonly places: readonly PlaceSize[];
}

/** The coordinator's own desk, where it sits with no item in hand. Every other desk has its item's id. */
export const LEAD_DESK = COORDINATOR;
/** It always stands in the first place. */
const LEAD_PLACE = 0;
const NOBODY: Seating = { desks: [], seats: new Map() };

/** Among those who sit down at the same moment, whoever makes the work comes first. */
const ORDER: Readonly<Record<WorkerRole, number>> = { [AGENT_ROLES.builder]: 0, [COORDINATOR]: 1, [AGENT_ROLES.reviewer]: 2, [AGENT_ROLES.judge]: 3, [HELPER]: 4 };

interface Sitter {
  readonly workerId: string;
  readonly deskId: string;
  readonly role: WorkerRole;
  readonly number: number | null;
  /** It left its item unfinished: the chair is its own, and empty. */
  readonly gone: boolean;
}

interface OpenDesk {
  readonly id: string;
  readonly place: number;
  near: number;
  far: number;
  readonly chairs: Map<string, Chair>;
  /** Candidates are made or judged at it: it stays theirs, with what they came to, until the item is closed. */
  contested: boolean;
}

const isInHand = (floor: LiveFloor, itemId: string): boolean => {
  const station = floor.stations.get(itemId);
  return station !== undefined && IN_HAND.has(station.state) && station.left === null;
};

/**
 * The desk the coordinator sits at: that of the item it works itself, else of one that came back to
 * it, else its own. An item a Builder has in hand is the Builder's, whoever started it.
 */
const coordinatorDesk = (floor: LiveFloor, coordinator: FloorWorker, current: string | undefined): string => {
  const others = [...floor.workers.values()].filter((worker) => worker.id !== COORDINATOR);
  const { itemId } = coordinator;
  if (itemId !== null && isInHand(floor, itemId) && !others.some((worker) => worker.itemId === itemId && WORKING_ROLES.has(worker.role))) return itemId;
  const held = [...floor.stations.values()].filter((station) => isInHand(floor, station.itemId) && !others.some((worker) => worker.itemId === station.itemId));
  if (held.some((station) => station.itemId === current)) return current ?? LEAD_DESK;
  const latest = held.toSorted((left, right) => Date.parse(right.since ?? "") - Date.parse(left.since ?? "") || left.itemId.localeCompare(right.itemId))[0];
  return latest?.itemId ?? LEAD_DESK;
};

/** The desk of `worker`; null for one that has none. */
const deskOf = (floor: LiveFloor, worker: FloorWorker, current: string | undefined): string | null => {
  if (worker.id === COORDINATOR) return coordinatorDesk(floor, worker, current);
  return worker.itemId ?? (worker.role === HELPER ? LEAD_DESK : null);
};

/** Everyone with a chair at this moment, a helper whose item is not known at the coordinator's own desk, in the order they choose it, whatever order the records came in. */
const sittersOf = (floor: LiveFloor, current: string | undefined): readonly Sitter[] => {
  const sitters = [...floor.workers.values()].flatMap((worker): readonly Sitter[] => {
    const deskId = deskOf(floor, worker, current);
    return worker.state === WORKER_STATES.away || deskId === null ? [] : [{ workerId: worker.id, deskId, role: worker.role, number: worker.number, gone: false }];
  });
  const gone = [...floor.stations.values()].flatMap(({ left }): readonly Sitter[] =>
    left === null || floor.workers.has(left.workerId) ? [] : [{ workerId: left.workerId, deskId: left.itemId, role: AGENT_ROLES.builder, number: null, gone: true }]);
  return [...sitters, ...gone].sort((left, right) => left.deskId.localeCompare(right.deskId) || ORDER[left.role] - ORDER[right.role] || (left.number ?? 0) - (right.number ?? 0) || left.workerId.localeCompare(right.workerId));
};

const firstFree = (taken: ReadonlySet<number>): number => {
  let free = 0;
  while (taken.has(free)) free += 1;
  return free;
};

/** The desks of a shift while its moments are applied in order. */
class Desks {
  readonly #open = new Map<string, OpenDesk>();
  readonly #places: { near: number; far: number; contested: boolean }[] = [];
  #seats: ReadonlyMap<string, DeskSeat> = new Map();
  /** Who wanted a chair at the last moment and which desks' items were in hand, and where that left everyone. */
  #settled: { readonly by: string; readonly seating: Seating } | null = null;

  get places(): readonly PlaceSize[] {
    return Array.from(this.#places, (place) => ({ ...place }));
  }

  seat(floor: LiveFloor, at: number): Seating {
    const current = this.#seats.get(COORDINATOR)?.deskId;
    const sitters = sittersOf(floor, current);
    // Most moments move nobody, and then the seating stays the one it was.
    const by = this.#wants(floor, sitters);
    if (this.#settled?.by === by) return this.#settled.seating;
    // A place stays taken through the moment its desk goes, so the next desk never lands on it.
    const taken = new Set([LEAD_PLACE, ...[...this.#open.values()].map((desk) => desk.place)]);
    for (const desk of this.#open.values()) this.#clear(desk, floor, sitters);
    const idle = this.#idle(sitters);
    for (const sitter of sitters) this.#sit(this.#open.get(sitter.deskId) ?? this.#stand(sitter.deskId, taken, idle), sitter);
    this.#seats = new Map(sitters.filter((sitter) => !sitter.gone).flatMap(({ workerId, deskId }) => {
      const chair = this.#open.get(deskId)?.chairs.get(workerId);
      if (chair === undefined) return [];
      const before = this.#seats.get(workerId);
      const stays = before?.deskId === deskId && before.side === chair.side && before.index === chair.index;
      return [[workerId, { ...chair, deskId, since: stays ? before.since : at }] as const];
    }));
    const desks = [...this.#open.values()]
      .map(({ id, place, near, far, chairs }) => ({ id, itemId: id === LEAD_DESK ? null : id, place, near, far, chairs: new Map(chairs) }))
      .sort((left, right) => left.place - right.place);
    const seating = { desks, seats: this.#seats };
    this.#settled = { by: this.#wants(floor, sitters), seating };
    return seating;
  }

  /** All that decides where everyone sits, in one text to compare. */
  #wants(floor: LiveFloor, sitters: readonly Sitter[]): string {
    const inHand = [...this.#open.keys()].map((id) => `${id} ${floor.stations.get(id)?.state ?? ""}`);
    return JSON.stringify([sitters.map(({ workerId, deskId, role, number, gone }) => [workerId, deskId, role, number, gone]), inHand]);
  }

  /** Takes a desk away once nobody sits there and its item is in nobody's hands; the coordinator keeps no chair it got up from. */
  #clear(desk: OpenDesk, floor: LiveFloor, sitters: readonly Sitter[]): void {
    const here = sitters.filter((sitter) => sitter.deskId === desk.id);
    const station = floor.stations.get(desk.id);
    if (here.length === 0 && (station === undefined || !IN_HAND.has(station.state))) this.#open.delete(desk.id);
    else if (!here.some((sitter) => sitter.workerId === COORDINATOR)) desk.chairs.delete(COORDINATOR);
  }

  /** The desks whose item is still in hand and whose people have all gone since an earlier moment, the nearest to the wall last. */
  #idle(sitters: readonly Sitter[]): OpenDesk[] {
    const kept = new Set([...sitters, ...this.#seats.values()].map(({ deskId }) => deskId));
    return [...this.#open.values()].filter((desk) => !kept.has(desk.id) && !desk.contested).sort((left, right) => right.place - left.place);
  }

  /** The desk of an item somebody comes to work on: an idle one as it stands, or a new one where there is a place nearer to the wall. */
  #stand(id: string, taken: Set<number>, idle: OpenDesk[]): OpenDesk {
    const free = id === LEAD_DESK ? LEAD_PLACE : firstFree(taken);
    const left = (idle.at(-1)?.place ?? Infinity) < free ? idle.pop() : undefined;
    if (left !== undefined) this.#open.delete(left.id);
    const { place, near, far } = left ?? { place: free, near: 1, far: 0 };
    const desk: OpenDesk = { id, place, near, far, chairs: new Map(), contested: false };
    taken.add(place);
    this.#open.set(id, desk);
    return desk;
  }

  #sit(desk: OpenDesk, { workerId, role, number }: Sitter): void {
    if (number !== null) desk.contested = true;
    if (!desk.chairs.has(workerId)) {
      const side = READING_ROLES.has(role) ? SIDES.far : SIDES.near;
      const index = firstFree(new Set([...desk.chairs.values()].filter((chair) => chair.side === side).map((chair) => chair.index)));
      desk.chairs.set(workerId, { side, index });
      desk[side] = Math.max(desk[side], index + 1);
    }
    while (this.#places.length <= desk.place) this.#places.push({ near: 1, far: 0, contested: false });
    const place = this.#places[desk.place];
    if (place === undefined) return;
    place.near = Math.max(place.near, desk.near);
    place.far = Math.max(place.far, desk.far);
    place.contested ||= desk.contested;
  }
}

/**
 * Where everyone sat through a shift. Each item has one desk for its whole team, which stands from
 * when somebody first sits down there until the item is closed and the last of them has gone, and
 * gains a chair for each who joins. A desk its people have left with the item still in hand goes to
 * the next item that needs one, so the room holds those at work and not one desk for every item begun. The seating at a moment follows from the moments up to it alone,
 * so a shift still going and its archive agree on every one of them.
 */
export const seatingOf = (events: readonly NightEvent[]): SeatingHistory => {
  const desks = new Desks();
  const moments: { at: number; seating: Seating }[] = [];
  watchFloor(events, (floor, at) => {
    const seating = desks.seat(floor, at);
    if (seating !== moments.at(-1)?.seating) moments.push({ at, seating });
  });
  return { moments, places: desks.places };
};

/** The seating as it stood at `at`. */
export const seatingAt = ({ moments }: SeatingHistory, at: number): Seating => moments.findLast((moment) => moment.at <= at)?.seating ?? NOBODY;
