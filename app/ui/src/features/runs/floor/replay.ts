import type { RunItem } from "@contracts/runs";
import { ITEM_STATES } from "@contracts/runs";
import type { TimelineEvent, TimelineKind } from "@contracts/timeline";
import { TIMELINE_KINDS } from "@contracts/timeline";

export const STATION_STATES = { waiting: "waiting", working: "working", done: "done", stopped: "stopped" } as const;
export type StationState = (typeof STATION_STATES)[keyof typeof STATION_STATES];

export const WORKER_STATES = { working: "working", paused: "paused", away: "away" } as const;
export type WorkerState = (typeof WORKER_STATES)[keyof typeof WORKER_STATES];

export const COORDINATOR = "coordinator";

/** One punch-list item as a station on the floor. */
export interface FloorStation {
  readonly itemId: string;
  readonly number: number;
  readonly title: string;
  readonly state: StationState;
  /** A decision parked at this station and not yet answered. */
  readonly decisionId: string | null;
}

/** The coordinator or a helper, and the station it stands at. */
export interface FloorWorker {
  readonly id: string;
  readonly role: "coordinator" | "helper";
  readonly itemId: string | null;
  readonly state: WorkerState;
}

export interface FloorState {
  readonly stations: readonly FloorStation[];
  readonly workers: readonly FloorWorker[];
  /** The shift waits out a usage limit until the watchman brings it back. */
  readonly paused: boolean;
  readonly ended: boolean;
  /** The latest moment at or before the time shown. */
  readonly last: TimelineEvent | null;
}

const helperId = (itemId: string): string => `helper-${itemId}`;

/** The span the timeline covers, from its first moment to its last; null before anything happened. */
export const spanOf = (events: readonly TimelineEvent[]): { readonly from: number; readonly to: number } | null => {
  const times = events.map((event) => Date.parse(event.at)).filter((time) => !Number.isNaN(time));
  return times.length === 0 ? null : { from: Math.min(...times), to: Math.max(...times) };
};

type MutableStation = { -readonly [K in keyof FloorStation]: FloorStation[K] };

/** The floor while moments are applied to it. */
interface Floor {
  readonly stations: Map<string, MutableStation>;
  readonly workers: Map<string, FloorWorker>;
  paused: boolean;
  ended: boolean;
}

const coordinatorAt = (itemId: string | null, state: WorkerState): FloorWorker => ({ id: COORDINATOR, role: "coordinator", itemId, state });

type Apply = (floor: Floor, event: TimelineEvent, station: MutableStation | undefined) => void;

/** What each kind of moment changes on the floor. */
const APPLY: Readonly<Record<TimelineKind, Apply>> = {
  [TIMELINE_KINDS.start]: (floor) => {
    floor.workers.set(COORDINATOR, coordinatorAt(null, WORKER_STATES.working));
  },
  [TIMELINE_KINDS.itemStarted]: (floor, event, station) => {
    if (station !== undefined) station.state = STATION_STATES.working;
    floor.workers.set(COORDINATOR, coordinatorAt(event.itemId, floor.paused ? WORKER_STATES.paused : WORKER_STATES.working));
  },
  [TIMELINE_KINDS.itemFinished]: (_floor, _event, station) => {
    if (station !== undefined) station.state = STATION_STATES.done;
  },
  [TIMELINE_KINDS.helperJoined]: (floor, event, station) => {
    if (event.itemId === null) return;
    floor.workers.set(helperId(event.itemId), { id: helperId(event.itemId), role: "helper", itemId: event.itemId, state: WORKER_STATES.working });
    if (station?.state === STATION_STATES.waiting) station.state = STATION_STATES.working;
  },
  [TIMELINE_KINDS.helperEnded]: (floor, event) => {
    if (event.itemId !== null) floor.workers.delete(helperId(event.itemId));
  },
  [TIMELINE_KINDS.usageLimit]: (floor) => {
    floor.paused = true;
    const coordinator = floor.workers.get(COORDINATOR);
    if (coordinator !== undefined) floor.workers.set(COORDINATOR, { ...coordinator, state: WORKER_STATES.paused });
  },
  [TIMELINE_KINDS.revival]: (floor, event) => {
    floor.paused = false;
    const coordinator = floor.workers.get(COORDINATOR);
    floor.workers.set(COORDINATOR, coordinatorAt(event.itemId ?? coordinator?.itemId ?? null, WORKER_STATES.working));
  },
  [TIMELINE_KINDS.decisionParked]: (_floor, event, station) => {
    if (station !== undefined) station.decisionId = event.decisionId;
  },
  [TIMELINE_KINDS.decisionAnswered]: (floor, event) => {
    for (const candidate of floor.stations.values()) if (candidate.decisionId === event.decisionId) candidate.decisionId = null;
  },
  [TIMELINE_KINDS.clockOut]: (floor) => {
    floor.ended = true;
    floor.workers.set(COORDINATOR, coordinatorAt(null, WORKER_STATES.away));
  },
};

/**
 * The floor as the shift stood at one moment: each moment up to `at` applied in order. Items no moment
 * names stay waiting; once the timeline has run out, an item the punch list marks stopped shows stopped.
 */
export const floorAt = (items: readonly RunItem[], events: readonly TimelineEvent[], at: number): FloorState => {
  const floor: Floor = {
    stations: new Map(items.map((item) => [item.id, { itemId: item.id, number: item.number, title: item.title, state: STATION_STATES.waiting, decisionId: null }])),
    workers: new Map(),
    paused: false,
    ended: false,
  };
  let last: TimelineEvent | null = null;
  const ordered = [...events].sort((left, right) => Date.parse(left.at) - Date.parse(right.at));
  for (const event of ordered) {
    if (Date.parse(event.at) > at) break;
    last = event;
    APPLY[event.kind](floor, event, event.itemId === null ? undefined : floor.stations.get(event.itemId));
  }

  const span = spanOf(events);
  if (span !== null && at >= span.to) {
    for (const item of items) {
      const station = floor.stations.get(item.id);
      if (station !== undefined && item.state === ITEM_STATES.stopped) station.state = STATION_STATES.stopped;
    }
  }
  return { stations: [...floor.stations.values()], workers: [...floor.workers.values()], paused: floor.paused, ended: floor.ended, last };
};
