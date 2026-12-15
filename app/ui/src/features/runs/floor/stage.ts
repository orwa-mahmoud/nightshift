import { plainText, parseInline } from "@shared/markdown/parse";
import type { Cast } from "./cast";
import type { FloorState, FloorStation, StationState } from "./replay";
import { COORDINATOR, STATION_STATES, WORKER_STATES } from "./replay";

/** One figure at a moment: on the bench, or at its desk with the papers it has in hand. */
export interface Actor {
  readonly figureId: string;
  /** Who it is in the shift just then; null on the bench. */
  readonly workerId: string | null;
  readonly coordinates: boolean;
  /** Where its desk stands; null on the bench. */
  readonly slot: number | null;
  /** The items in its hands, the one it works on last. */
  readonly papers: readonly string[];
  readonly asleep: boolean;
}

/** One item as a paper: on the plan board, or in somebody's hands. */
export interface Paper {
  readonly itemId: string;
  readonly number: number;
  readonly title: string;
  readonly state: StationState;
  readonly failed: boolean;
  readonly decisionIds: readonly string[];
  /** The numbers of the items it waits for. */
  readonly after: readonly number[];
  /** The figures that have it; empty while it hangs on the board. */
  readonly holders: readonly string[];
}

/** The workshop at one moment: who is where, and where each paper is. */
export interface Stage {
  readonly actors: readonly Actor[];
  readonly papers: readonly Paper[];
  readonly paused: boolean;
}

const IN_HAND: ReadonlySet<StationState> = new Set([STATION_STATES.working, STATION_STATES.review]);

/** The item a worker is on goes last: the one its screen shows. */
const currentLast = (papers: readonly string[], current: string | null): readonly string[] => (current !== null && papers.includes(current) ? [...papers.filter((id) => id !== current), current] : papers);

/**
 * Places everyone for the floor as it stood at `at`. A helper has the paper of its item; the
 * coordinator has every other paper in hand; the rest hang on the board. Whoever has no part in the
 * shift just then sleeps on the bench, and a coordinator with nothing in hand dozes at its desk.
 */
export const stageAt = (state: FloorState, cast: Cast, at: number): Stage => {
  const turnOf = (workerId: string) => cast.turns.filter((turn) => turn.workerId === workerId && turn.from <= at).at(-1);
  const coordinator = state.workers.find((worker) => worker.id === COORDINATOR && worker.state !== WORKER_STATES.away);
  const coordinating = coordinator === undefined ? undefined : turnOf(COORDINATOR);
  const helpers = state.workers.filter((worker) => worker.id !== COORDINATOR).flatMap((worker) => {
    const turn = turnOf(worker.id);
    return turn === undefined ? [] : [{ worker, turn }];
  });
  const holdersOf = (station: FloorStation): readonly string[] => {
    if (!IN_HAND.has(station.state)) return [];
    const helping = helpers.filter(({ worker }) => worker.itemId === station.itemId).map(({ turn }) => turn.figureId);
    if (helping.length > 0) return helping;
    return coordinating === undefined ? [] : [coordinating.figureId];
  };
  const numberOf = new Map(state.stations.map((station) => [station.itemId, station.number]));
  const papers = state.stations.map((station): Paper => ({
    itemId: station.itemId,
    number: station.number,
    title: plainText(parseInline(station.title)),
    state: station.state,
    failed: station.failed,
    decisionIds: station.decisionIds,
    after: station.waitingOn.flatMap((id) => numberOf.get(id) ?? []),
    holders: holdersOf(station),
  }));
  const actors = cast.figures.map((figure): Actor => {
    const coordinates = coordinating?.figureId === figure.id;
    const helping = helpers.find(({ turn }) => turn.figureId === figure.id);
    const current = coordinates ? (coordinator?.itemId ?? null) : (helping?.worker.itemId ?? null);
    const held = currentLast(papers.filter((paper) => paper.holders.includes(figure.id)).map((paper) => paper.itemId), current);
    const slot = coordinates ? coordinating.slot : (helping?.turn.slot ?? null);
    return {
      figureId: figure.id,
      workerId: coordinates ? COORDINATOR : (helping?.worker.id ?? null),
      coordinates,
      slot,
      papers: held,
      asleep: slot === null || held.length === 0 || (coordinates && state.paused),
    };
  });
  return { actors, papers, paused: state.paused };
};
