import type { FloorState, FloorStation, FloorWorker } from "./replay";
import { COORDINATOR, HELPER, STATION_STATES, WORKER_STATES } from "./replay";

/** A decision waiting for the owner, and the station it was parked at; null for one that names no item. */
interface WaitingDecision {
  readonly decisionId: string;
  readonly itemId: string | null;
}

/** The floor at one moment, read as the lists a person scans: each entry is one record to open. */
export interface FloorGlance {
  /** Everyone on the floor with work in hand, the coordinator first. */
  readonly workers: readonly FloorWorker[];
  /** The stations someone is working or reviewing at this moment. */
  readonly active: readonly FloorStation[];
  readonly blocked: readonly FloorStation[];
  readonly review: readonly FloorStation[];
  /** Stations a Reviewer handed back, until one approves them or they are done. */
  readonly returned: readonly FloorStation[];
  readonly decisions: readonly WaitingDecision[];
  readonly failed: readonly FloorStation[];
  /** Stations worked more than once because an earlier try failed. */
  readonly retried: readonly FloorStation[];
  readonly finished: readonly FloorStation[];
}

const ACTIVE: ReadonlySet<string> = new Set([STATION_STATES.working, STATION_STATES.review]);

/** The floor's state as lists; it adds nothing the state does not hold. The coordinator is at the item whose desk it sits at, which `seatedAt` gives once the floor is laid out. */
export const glanceOf = (state: FloorState, seatedAt?: string | null): FloorGlance => {
  const where = (match: (station: FloorStation) => boolean) => state.stations.filter(match);
  const helped = new Set(state.workers.filter((worker) => worker.role !== COORDINATOR && worker.role !== HELPER).map((worker) => worker.itemId));
  const inHand = new Set(state.stations.filter((station) => ACTIVE.has(station.state) && station.left === null && station.tries > 0).map((station) => station.itemId));
  /** The coordinator looks in on an item an agent holds, one an agent left and nobody took up, or one already closed: none is its own work. */
  const ownItem = (itemId: string | null) => (itemId !== null && inHand.has(itemId) && !helped.has(itemId) ? itemId : null);
  return {
    // Nobody works on anything while the shift is paused, or once it has clocked out.
    workers: state.pause !== null || state.ended ? [] : state.workers.filter((worker) => worker.state !== WORKER_STATES.away).map((worker) => (worker.role === COORDINATOR ? { ...worker, itemId: seatedAt === undefined ? ownItem(worker.itemId) : seatedAt } : worker)),
    active: where((station) => ACTIVE.has(station.state)),
    blocked: where((station) => station.state === STATION_STATES.blocked),
    review: where((station) => station.state === STATION_STATES.review),
    returned: where((station) => station.returns > 0 && !station.approved && station.state !== STATION_STATES.done),
    decisions: [
      ...state.stations.flatMap((station) => station.decisionIds.map((decisionId) => ({ decisionId, itemId: station.itemId }))),
      ...state.decisionIds.map((decisionId) => ({ decisionId, itemId: null })),
    ],
    failed: where((station) => station.failed),
    retried: where((station) => station.tries > 1),
    finished: where((station) => station.state === STATION_STATES.done),
  };
};
