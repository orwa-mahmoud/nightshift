import type { ShiftHistory, ShiftItem, ShiftPause } from "@contracts/shifts";
import { ITEM_STATES, AGENT_ROLES } from "@contracts/shifts";
import type { LeaveReason, TimelineEvent, TimelineHelper, TimelineKind, TimelineResponse } from "@contracts/timeline";
import type { NightEvent } from "../night";
import { REVIEW_STEPS, TIMELINE_KINDS } from "@contracts/timeline";
import type { ReviewStep } from "./scene/review-state";
import { byTime } from "@core/time";

export const STATION_STATES = {
  waiting: "waiting",
  /** Not started, and an item it comes after is not done yet. */
  blocked: "blocked",
  working: "working",
  /** A reviewer has it. */
  review: "review",
  done: "done",
  stopped: "stopped",
} as const;
export type StationState = (typeof STATION_STATES)[keyof typeof STATION_STATES];

export const WORKER_STATES = { working: "working", paused: "paused", away: "away" } as const;
type WorkerState = (typeof WORKER_STATES)[keyof typeof WORKER_STATES];

export const COORDINATOR = "coordinator";

/** An agent noticed at work that is no Builder, Reviewer or Judge. */
export const HELPER = "helper";

/** What an agent on the floor is there for, as its moments say. */
type AgentsRole = NonNullable<TimelineEvent["role"]>;
/** Who stands on the floor: the coordinator, an agent in one of its roles, or a helper. */
export type WorkerRole = typeof COORDINATOR | typeof HELPER | AgentsRole;

/** Items each item comes after, by id. */
type ItemOrder = TimelineResponse["after"];

/** An agent that left an item before it was done, and why, as the records say it. */
export interface Exit {
  /** The moment it left, by its id. */
  readonly id: string;
  readonly workerId: string;
  readonly itemId: string;
  readonly reason: LeaveReason;
  /** Its own words about it; null when it said none. */
  readonly said: string | null;
  /** When, as a time. */
  readonly at: number;
}

/** One punch-list item as a station on the floor. */
export interface FloorStation {
  readonly itemId: string;
  readonly number: number;
  readonly title: string;
  readonly state: StationState;
  /** The decisions parked at this station and not yet answered. */
  readonly decisionIds: readonly string[];
  /** The items it comes after that are not done at this moment. */
  readonly waitingOn: readonly string[];
  /** Its last worker failed or it stopped, and no work on it has begun since. */
  readonly failed: boolean;
  /** Whoever worked it left, and nobody has taken it up since: its paper lies on the empty desk. */
  readonly left: Exit | null;
  /** How many times work on it began: once, and once more after each failure. */
  readonly tries: number;
  /** How many times a Reviewer handed it back: as its verdicts say, or, where none is recorded, each time it ended with the item still open. */
  readonly returns: number;
  /** A Reviewer approved it, and nobody has asked for changes since. */
  readonly approved: boolean;
  /** When the records last said anything about it; null when they never have. */
  readonly since: string | null;
}

/** The coordinator or an agent, and the station it stands at. */
export interface FloorWorker {
  readonly id: string;
  readonly role: WorkerRole;
  /** The number an attempt or a judge works; null for everyone else. */
  readonly number: number | null;
  /** Null for the coordinator with none, and for a helper whose item is not known. */
  readonly itemId: string | null;
  readonly state: WorkerState;
  /** What is known of it, for a helper. */
  readonly helper?: TimelineHelper;
}

/** A decision waiting for the owner, as it was parked. */
export interface ParkedDecision {
  readonly decisionId: string;
  /** The item it was parked at; null for one that names no item. */
  readonly itemId: string | null;
  /** The agent whose moment parked it; null when the moment names no agent. */
  readonly by: string | null;
}

/** A stretch in which nothing worked on the shift, and why. Times are in milliseconds. */
export interface ShiftBreak extends Pick<ShiftPause, "why" | "said"> {
  readonly from: number;
  /** Null while it lasts. */
  readonly to: number | null;
}

/** The pauses of a shift, in order; a shift whose records keep none has none. */
export const breaksOf = (history: Pick<ShiftHistory, "pauses"> | undefined): readonly ShiftBreak[] =>
  (history?.pauses ?? []).map(({ from, to, why, said }) => ({ from: Date.parse(from), to: to === null ? null : Date.parse(to), why, said })).filter(({ from }) => !Number.isNaN(from));

export interface FloorState {
  readonly stations: readonly FloorStation[];
  readonly workers: readonly FloorWorker[];
  /** Decisions waiting for the owner that name no item. */
  readonly decisionIds: readonly string[];
  /** Every decision waiting for the owner, at an item or not, in the order they were parked. */
  readonly parked: readonly ParkedDecision[];
  /** Every agent that left its item so far, in order. */
  readonly exits: readonly Exit[];
  /** The shift waits out a usage limit until the watchman brings it back. */
  readonly paused: boolean;
  /** The pause it stands in, whoever or whatever made it; null while it is worked, or over. */
  readonly pause: ShiftBreak | null;
  readonly ended: boolean;
  /** The latest moment at or before the time shown. */
  readonly last: NightEvent | null;
}

/** The floor whose coordinator is gone, as the app finds it although no moment says so: its desk is empty. */
export const withoutCoordinator = (state: FloorState): FloorState => ({ ...state, workers: state.workers.filter((worker) => worker.id !== COORDINATOR) });

/** The floor of a shift that is over although no moment says so, as when its last items were closed by hand: they are done, and nobody is at work. */
export const finishedFloor = (state: FloorState, items: readonly ShiftItem[]): FloorState => {
  const ticked = new Set(items.filter((item) => item.state === ITEM_STATES.ticked).map(({ id }) => id));
  return {
    ...state,
    stations: state.stations.map((station) => (ticked.has(station.itemId) ? { ...station, state: STATION_STATES.done, failed: false, left: null, waitingOn: [] } : station)),
    workers: [],
    paused: false,
    pause: null,
    ended: true,
  };
};

/** The key its words go by: a Builder with a number makes that candidate. */
export const roleKey = (role: WorkerRole, number: number | null): WorkerRole | "candidate" => (role === AGENT_ROLES.builder && number !== null ? "candidate" : role);

/** An agent's figure: its role, number and item, as its folder under the shift's agents is named. */
export const workerId = (role: AgentsRole, number: number | null, itemId: string): string => `${role}${number === null ? "" : String(number)}-${itemId}`;

/** The agent a moment is about; null for a moment of no agent on an item. One that says no role is a Builder's. */
export const agentOfMoment = ({ role, number, itemId, helper }: Pick<NightEvent, "role" | "number" | "itemId" | "helper">): Pick<FloorWorker, "id" | "role" | "number" | "helper"> | null => {
  if (helper !== undefined) return { id: `${HELPER}-${helper.id}`, role: HELPER, number: null, helper };
  if (itemId === null) return null;
  const known = role ?? AGENT_ROLES.builder;
  return { id: workerId(known, number, itemId), role: known, number };
};

/** The span of a shift whose moments came at `times`, which are in order; null before anything happened. */
export const spanOf = (times: readonly number[]): { readonly from: number; readonly to: number } | null => {
  const [from, to] = [times[0], times.at(-1)];
  return from === undefined || to === undefined ? null : { from, to };
};

type MutableStation = { -readonly [K in keyof FloorStation]: FloorStation[K] };

/** The states of an item somebody has taken from the plan and nobody has closed. */
export const IN_HAND: ReadonlySet<StationState> = new Set([STATION_STATES.working, STATION_STATES.review]);

/** The floor while moments are applied to it. */
interface Floor {
  readonly stations: Map<string, MutableStation>;
  readonly workers: Map<string, FloorWorker>;
  decisionIds: string[];
  parked: ParkedDecision[];
  readonly exits: Exit[];
  paused: boolean;
  ended: boolean;
}

/** The floor right after a moment, for whoever follows a timeline along; the next moment changes it. */
export interface LiveFloor {
  readonly stations: ReadonlyMap<string, FloorStation>;
  readonly workers: ReadonlyMap<string, FloorWorker>;
}

/** An item that closed needs nobody any more, whether or not the records say when each of them ended. A helper's record always does. */
const sendAway = (floor: Floor, itemId: string | null): void => {
  for (const worker of floor.workers.values()) if (worker.id !== COORDINATOR && worker.role !== HELPER && worker.itemId === itemId) floor.workers.delete(worker.id);
};

const coordinatorAt = (itemId: string | null, state: WorkerState): FloorWorker => ({ id: COORDINATOR, role: COORDINATOR, number: null, itemId, state });

/** Work on a station begins: the first time, or again after it failed, is one more try. */
const begin = (station: MutableStation): void => {
  if (station.tries === 0 || station.failed || station.left !== null) station.tries += 1;
  station.failed = false;
  station.left = null;
  if (station.state !== STATION_STATES.review) station.state = STATION_STATES.working;
};

/** Roles whose work is the item's own. */
export const WORKING_ROLES: ReadonlySet<WorkerRole> = new Set([AGENT_ROLES.builder]);
/** Roles that look at work already done: they read it, and write none of it. */
export const READING_ROLES: ReadonlySet<WorkerRole> = new Set([AGENT_ROLES.reviewer, AGENT_ROLES.judge]);

type Apply = (floor: Floor, event: NightEvent, station: MutableStation | undefined) => void;

const finish: Apply = (floor, event, station) => {
  sendAway(floor, event.itemId);
  if (station === undefined) return;
  station.state = STATION_STATES.done;
  station.failed = false;
  station.left = null;
};

/** A moment that changes nothing anybody on the floor does. */
const nothingMoves: Apply = () => undefined;

/** An item nobody has taken up is worked while a helper is at it, and waits again once the last of them has gone. */
const helperMoves = (floor: Floor, station: MutableStation | undefined): void => {
  if (station === undefined || station.tries > 0) return;
  const helped = [...floor.workers.values()].some((worker) => worker.role === HELPER && worker.itemId === station.itemId);
  if (helped && station.state === STATION_STATES.waiting) station.state = STATION_STATES.working;
  else if (!helped && station.state === STATION_STATES.working) station.state = STATION_STATES.waiting;
};

/** What each kind of moment changes on the floor. */
const APPLY: Readonly<Record<TimelineKind, Apply>> = {
  // A shift that starts again after a clock-out or a usage limit is working again.
  [TIMELINE_KINDS.start]: (floor) => {
    floor.paused = false;
    floor.ended = false;
    floor.workers.set(COORDINATOR, coordinatorAt(null, WORKER_STATES.working));
  },
  [TIMELINE_KINDS.itemStarted]: (floor, event, station) => {
    floor.ended = false;
    if (station !== undefined) begin(station);
    floor.workers.set(COORDINATOR, coordinatorAt(event.itemId, floor.paused ? WORKER_STATES.paused : WORKER_STATES.working));
  },
  [TIMELINE_KINDS.itemFinished]: finish,
  // The owner's own mark closes the item as an agent's tick does, and can be taken back.
  [TIMELINE_KINDS.itemClosed]: finish,
  [TIMELINE_KINDS.itemTakenBack]: (_floor, _event, station) => {
    if (station !== undefined) station.state = STATION_STATES.waiting;
  },
  // The list says which stations there are; an item that left it needs nobody any more.
  [TIMELINE_KINDS.itemAdded]: nothingMoves,
  [TIMELINE_KINDS.itemChanged]: nothingMoves,
  [TIMELINE_KINDS.itemMoved]: (floor, event) => { sendAway(floor, event.itemId); },
  [TIMELINE_KINDS.itemRemoved]: (floor, event) => { sendAway(floor, event.itemId); },
  [TIMELINE_KINDS.itemStopped]: (floor, event, station) => {
    sendAway(floor, event.itemId);
    if (station === undefined) return;
    station.state = STATION_STATES.stopped;
    station.failed = true;
  },
  [TIMELINE_KINDS.agentJoined]: (floor, event, station) => {
    const agent = agentOfMoment(event);
    if (agent === null) return;
    const { role } = agent;
    // Somebody handed the item out, also where the records tell no moment of the coordinator's own.
    if (!floor.workers.has(COORDINATOR)) floor.workers.set(COORDINATOR, coordinatorAt(null, WORKER_STATES.working));
    floor.workers.set(agent.id, { ...agent, itemId: event.itemId, state: WORKER_STATES.working });
    if (role === HELPER) {
      helperMoves(floor, station);
      return;
    }
    if (station === undefined || station.state === STATION_STATES.done) return;
    if (role === AGENT_ROLES.reviewer) station.state = STATION_STATES.review;
    else if (WORKING_ROLES.has(role)) begin(station);
  },
  [TIMELINE_KINDS.agentEnded]: (floor, event, station) => {
    const agent = agentOfMoment(event);
    if (agent === null) return;
    const { id, role } = agent;
    const wasHere = floor.workers.delete(id);
    if (role === HELPER || event.itemId === null) {
      helperMoves(floor, station);
      return;
    }
    // It went when its item closed: how its session ended later is no departure from the item.
    if (!wasHere && station !== undefined && !IN_HAND.has(station.state)) return;
    const exit = event.left === null ? null : { id: event.id, workerId: id, itemId: event.itemId, reason: event.left, said: event.said, at: Date.parse(event.at) };
    if (exit !== null) floor.exits.push(exit);
    if (station === undefined || station.state === STATION_STATES.done) return;
    // Somebody who left is told as that; the item itself has not failed.
    if (event.failed && exit === null) station.failed = true;
    if (WORKING_ROLES.has(role)) station.left = exit;
    if (role === AGENT_ROLES.reviewer && station.state === STATION_STATES.review) {
      station.state = STATION_STATES.working;
      if (!event.failed) station.returns += 1;
    }
  },
  [TIMELINE_KINDS.usageLimit]: (floor) => {
    floor.paused = true;
    const coordinator = floor.workers.get(COORDINATOR);
    if (coordinator !== undefined) floor.workers.set(COORDINATOR, { ...coordinator, state: WORKER_STATES.paused });
  },
  [TIMELINE_KINDS.revival]: (floor, event) => {
    floor.paused = false;
    floor.ended = false;
    const coordinator = floor.workers.get(COORDINATOR);
    floor.workers.set(COORDINATOR, coordinatorAt(event.itemId ?? coordinator?.itemId ?? null, WORKER_STATES.working));
  },
  [TIMELINE_KINDS.decisionParked]: (floor, event, station) => {
    if (event.decisionId === null) return;
    const id = event.decisionId;
    const by = event.role === null || event.itemId === null ? null : workerId(event.role, event.number, event.itemId);
    floor.parked = [...floor.parked.filter((known) => known.decisionId !== id), { decisionId: id, itemId: station?.itemId ?? null, by }];
    if (station === undefined) floor.decisionIds = [...floor.decisionIds.filter((known) => known !== id), id];
    else station.decisionIds = [...station.decisionIds.filter((known) => known !== id), id];
  },
  [TIMELINE_KINDS.decisionAnswered]: (floor, event) => {
    floor.parked = floor.parked.filter((known) => known.decisionId !== event.decisionId);
    floor.decisionIds = floor.decisionIds.filter((id) => id !== event.decisionId);
    for (const candidate of floor.stations.values()) candidate.decisionIds = candidate.decisionIds.filter((id) => id !== event.decisionId);
  },
  [TIMELINE_KINDS.clockOut]: (floor) => {
    floor.ended = true;
    floor.workers.set(COORDINATOR, coordinatorAt(null, WORKER_STATES.away));
  },
};

const stationOf = (item: Pick<ShiftItem, "id" | "number" | "title">): MutableStation => ({
  itemId: item.id,
  number: item.number,
  title: item.title,
  state: STATION_STATES.waiting,
  decisionIds: [],
  waitingOn: [],
  failed: false,
  left: null,
  tries: 0,
  returns: 0,
  approved: false,
  since: null,
});

/** A timeline with the moments that arrived since it was read, each at its own time: one may be told later than it happened. */
export const withLive = (events: readonly NightEvent[], arrived: readonly NightEvent[]): readonly NightEvent[] => {
  const known = new Set(events.map((event) => event.id));
  const fresh = arrived.filter((event) => {
    if (known.has(event.id)) return false;
    known.add(event.id);
    return true;
  });
  return fresh.length === 0 ? events : [...events, ...fresh].toSorted(byTime);
};

interface Timed {
  readonly event: NightEvent;
  readonly at: number;
}
const sorted = new WeakMap<readonly NightEvent[], readonly Timed[]>();
/** The moments in time order. A timeline is put in order once, however often the floor is asked for another moment of it. */
const inOrder = (events: readonly NightEvent[]): readonly Timed[] => {
  const known = sorted.get(events);
  if (known !== undefined) return known;
  const ordered = events.map((event) => ({ event, at: Date.parse(event.at) })).filter(({ at }) => !Number.isNaN(at)).sort((left, right) => left.at - right.at);
  sorted.set(events, ordered);
  return ordered;
};

const emptyFloor = (items: readonly Parameters<typeof stationOf>[0][]): Floor => ({ stations: new Map(items.map((item) => [item.id, stationOf(item)])), workers: new Map(), decisionIds: [], parked: [], exits: [], paused: false, ended: false });

const apply = (floor: Floor, event: NightEvent): void => {
  const station = event.itemId === null ? undefined : floor.stations.get(event.itemId);
  APPLY[event.kind](floor, event, station);
  if (station !== undefined) station.since = event.at;
};

/** Applies each moment up to `at` in time order, and gives the last one applied. */
const replayTo = (floor: Floor, events: readonly NightEvent[], at: number): NightEvent | null => {
  let last: NightEvent | null = null;
  for (const { event, at: time } of inOrder(events)) {
    if (time > at) break;
    last = event;
    apply(floor, event);
  }
  return last;
};

/**
 * Shows the floor after each time the timeline names, in order, once everything recorded at that time
 * has happened. Its stations are the items the moments name.
 */
export const watchFloor = (events: readonly NightEvent[], see: (floor: LiveFloor, at: number) => void): void => {
  const ordered = inOrder(events);
  const floor = emptyFloor([...new Set(ordered.flatMap(({ event }) => event.itemId ?? []))].map((id) => ({ id, number: 0, title: "" })));
  ordered.forEach(({ event, at }, index) => {
    apply(floor, event);
    if (ordered[index + 1]?.at !== at) see(floor, at);
  });
};

/** Once the timeline has run out, an item the punch list marks stopped shows stopped. */
const stopLeftovers = (floor: Floor, items: readonly ShiftItem[]): void => {
  for (const item of items) {
    const station = floor.stations.get(item.id);
    if (station !== undefined && item.state === ITEM_STATES.stopped && station.state !== STATION_STATES.stopped) {
      station.state = STATION_STATES.stopped;
      station.failed = true;
    }
  }
};

/** Each station's items it still waits on; a waiting station with any is blocked. */
const markWaits = (floor: Floor, order: ItemOrder): void => {
  for (const station of floor.stations.values()) {
    station.waitingOn = (order[station.itemId] ?? []).filter((id) => floor.stations.get(id)?.state !== STATION_STATES.done);
    if (station.state === STATION_STATES.waiting && station.waitingOn.length > 0) station.state = STATION_STATES.blocked;
  }
};

/** What the Reviewers said of an item by then: how often they asked for changes, and whether the last word approves; null while there is no verdict at all. */
const verdictsBy = (steps: readonly Pick<ReviewStep, "kind" | "at">[] | undefined, at: number): Pick<FloorStation, "returns" | "approved"> | null => {
  const said = (steps ?? []).filter((step) => step.at <= at && (step.kind === REVIEW_STEPS.approved || step.kind === REVIEW_STEPS.changesRequested));
  return said.length === 0 ? null : { returns: said.filter(({ kind }) => kind === REVIEW_STEPS.changesRequested).length, approved: said.at(-1)?.kind === REVIEW_STEPS.approved };
};

/** What a shift records besides its moments, as far as the floor's state follows from it. */
export interface Beside {
  readonly pauses?: readonly ShiftBreak[];
  /** The steps of each item's reviews, by item. */
  readonly reviews?: ReadonlyMap<string, readonly Pick<ReviewStep, "kind" | "at">[]>;
}

/**
 * The floor as the shift stood at one moment: each moment up to `at` applied in order. Items no moment
 * names stay waiting, or blocked while an item they come after is not done; once the timeline has run
 * out, an item the punch list marks stopped shows stopped.
 */
export const floorAt = (items: readonly ShiftItem[], events: readonly NightEvent[], at: number, order: ItemOrder = {}, { pauses = [], reviews }: Beside = {}): FloorState => {
  const floor = emptyFloor(items);
  const last = replayTo(floor, events, at);
  const end = inOrder(events).at(-1)?.at;
  if (end !== undefined && at >= end) stopLeftovers(floor, items);
  markWaits(floor, order);
  for (const station of floor.stations.values()) Object.assign(station, verdictsBy(reviews?.get(station.itemId), at));
  const pause = pauses.find(({ from, to }) => from <= at && (to === null || at < to)) ?? null;
  return { stations: [...floor.stations.values()], workers: [...floor.workers.values()], decisionIds: floor.decisionIds, parked: floor.parked, exits: floor.exits, paused: floor.paused, pause, ended: floor.ended, last };
};
