import type { RunItem } from "@contracts/runs";
import { ITEM_STATES } from "@contracts/runs";
import type { TimelineEvent } from "@contracts/timeline";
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

/**
 * The floor as the shift stood at one moment: each moment up to `at` applied in order. Items no moment
 * names stay waiting; once the timeline has run out, an item the punch list marks stopped shows stopped.
 */
export const floorAt = (items: readonly RunItem[], events: readonly TimelineEvent[], at: number): FloorState => {
  const stations = new Map(items.map((item) => [item.id, { itemId: item.id, number: item.number, title: item.title, state: STATION_STATES.waiting as StationState, decisionId: null as string | null }]));
  const workers = new Map<string, FloorWorker>();
  let paused = false;
  let ended = false;
  let last: TimelineEvent | null = null;
  const span = spanOf(events);
  const ordered = [...events].sort((left, right) => Date.parse(left.at) - Date.parse(right.at));

  for (const event of ordered) {
    if (Date.parse(event.at) > at) break;
    last = event;
    const station = event.itemId === null ? undefined : stations.get(event.itemId);
    switch (event.kind) {
      case TIMELINE_KINDS.start:
        workers.set(COORDINATOR, { id: COORDINATOR, role: "coordinator", itemId: null, state: WORKER_STATES.working });
        break;
      case TIMELINE_KINDS.itemStarted:
        if (station !== undefined) station.state = STATION_STATES.working;
        workers.set(COORDINATOR, { id: COORDINATOR, role: "coordinator", itemId: event.itemId, state: paused ? WORKER_STATES.paused : WORKER_STATES.working });
        break;
      case TIMELINE_KINDS.itemFinished:
        if (station !== undefined) station.state = STATION_STATES.done;
        break;
      case TIMELINE_KINDS.helperJoined:
        if (event.itemId !== null) {
          workers.set(helperId(event.itemId), { id: helperId(event.itemId), role: "helper", itemId: event.itemId, state: WORKER_STATES.working });
          if (station !== undefined && station.state === STATION_STATES.waiting) station.state = STATION_STATES.working;
        }
        break;
      case TIMELINE_KINDS.helperEnded:
        if (event.itemId !== null) workers.delete(helperId(event.itemId));
        break;
      case TIMELINE_KINDS.usageLimit: {
        paused = true;
        const coordinator = workers.get(COORDINATOR);
        if (coordinator !== undefined) workers.set(COORDINATOR, { ...coordinator, state: WORKER_STATES.paused });
        break;
      }
      case TIMELINE_KINDS.revival: {
        paused = false;
        const coordinator = workers.get(COORDINATOR);
        workers.set(COORDINATOR, { id: COORDINATOR, role: "coordinator", itemId: event.itemId ?? coordinator?.itemId ?? null, state: WORKER_STATES.working });
        break;
      }
      case TIMELINE_KINDS.decisionParked:
        if (station !== undefined) station.decisionId = event.decisionId;
        break;
      case TIMELINE_KINDS.decisionAnswered:
        for (const candidate of stations.values()) if (candidate.decisionId === event.decisionId) candidate.decisionId = null;
        break;
      case TIMELINE_KINDS.clockOut:
        ended = true;
        workers.set(COORDINATOR, { id: COORDINATOR, role: "coordinator", itemId: null, state: WORKER_STATES.away });
        break;
    }
  }

  if (span !== null && at >= span.to) {
    for (const item of items) {
      const station = stations.get(item.id);
      if (station !== undefined && item.state === ITEM_STATES.stopped) station.state = STATION_STATES.stopped;
    }
  }
  return { stations: [...stations.values()], workers: [...workers.values()], paused, ended, last };
};
