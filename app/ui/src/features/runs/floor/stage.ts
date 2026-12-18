import { plainText, parseInline } from "@shared/markdown/parse";
import type { Cast } from "./cast";
import type { Exit, FloorState, FloorStation, ParkedDecision, StationState } from "./replay";
import { COORDINATOR, READING_ROLES, STATION_STATES, WORKER_STATES } from "./replay";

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
  /** It reads its paper rather than types: it looks at work already done, or gets work ready to give out. */
  readonly reads: boolean;
  /** The coordinator with nothing in hand while its helpers work: it waits on them. */
  readonly waits: boolean;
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
  /** The figures that have it; empty while it hangs on the board, or lies on the desk of one that left. */
  readonly holders: readonly string[];
  /** The desk it lies on since whoever worked it left; null while somebody has it, or it hangs on the board. */
  readonly left: Desertion | null;
}

/** The desk of a figure that left its item there. */
export interface Desertion {
  readonly figureId: string;
  readonly slot: number;
}

/** A figure that left its item before it was done, and who has taken it over since. */
export interface Departure extends Exit {
  readonly figureId: string;
  readonly slot: number;
  /** The figure that took the item over; null while nobody has. */
  readonly takenBy: string | null;
}

/** The workshop at one moment: who is where, and where each paper is. */
export interface Stage {
  readonly actors: readonly Actor[];
  readonly papers: readonly Paper[];
  /** Every decision waiting for the owner, at an item or not, in the order they were parked: the notes on the decisions board. */
  readonly decisionIds: readonly string[];
  /**
   * Who pins each decision's note up, by its id: the helper the parking moment names, else whoever has
   * its item in hand, else the coordinator as messenger. A decision with nobody at a desk to bring it has none.
   */
  readonly notedBy: ReadonlyMap<string, string>;
  /** Everyone who left an item before it was done, in order. */
  readonly departures: readonly Departure[];
  readonly paused: boolean;
}

const IN_HAND: ReadonlySet<StationState> = new Set([STATION_STATES.working, STATION_STATES.review]);

/** The item a worker is on goes last: the one its screen shows. */
const currentLast = (papers: readonly string[], current: string | null): readonly string[] => (current !== null && papers.includes(current) ? [...papers.filter((id) => id !== current), current] : papers);

/** Who brings each parked decision to the board, of those at a desk at this moment. */
const notersOf = (parked: readonly ParkedDecision[], actors: readonly Actor[], papers: readonly Paper[], paused: boolean): ReadonlyMap<string, string> => {
  const atDesk = actors.filter((actor) => actor.slot !== null);
  const messenger = paused ? undefined : atDesk.find((actor) => actor.coordinates)?.figureId;
  const noters = new Map<string, string>();
  for (const { decisionId, itemId, by } of parked) {
    const parker = by === null ? undefined : atDesk.find((actor) => actor.workerId === by)?.figureId;
    const holder = itemId === null ? undefined : papers.find((paper) => paper.itemId === itemId)?.holders.at(-1);
    const noter = parker ?? holder ?? messenger;
    if (noter !== undefined) noters.set(decisionId, noter);
  }
  return noters;
};

/**
 * Places everyone for the floor as it stood at `at`. A helper has the paper of its item; the
 * coordinator has every other paper in hand; the rest hang on the board. Whoever has no part in the
 * shift just then sleeps on the bench. A coordinator with nothing in hand reads while nobody else has
 * anything either, as it gets the work ready to give out, and waits on its helpers while they work.
 */
export const stageAt = (state: FloorState, cast: Cast, at: number): Stage => {
  const turnOf = (workerId: string) => cast.turns.findLast((turn) => turn.workerId === workerId && turn.from <= at);
  const coordinator = state.workers.find((worker) => worker.id === COORDINATOR && worker.state !== WORKER_STATES.away);
  const coordinating = coordinator === undefined ? undefined : turnOf(COORDINATOR);
  const helpers = state.workers.filter((worker) => worker.id !== COORDINATOR).flatMap((worker) => {
    const turn = turnOf(worker.id);
    return turn === undefined ? [] : [{ worker, turn }];
  });
  /** The desk a worker had when it left. */
  const deskOf = (exit: Exit): Desertion | null => {
    const turn = cast.turns.findLast((each) => each.workerId === exit.workerId && each.from <= exit.at);
    return turn === undefined ? null : { figureId: turn.figureId, slot: turn.slot };
  };
  const holdersOf = (station: FloorStation): readonly string[] => {
    if (!IN_HAND.has(station.state) || station.left !== null) return [];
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
    left: station.left === null ? null : deskOf(station.left),
  }));
  const departures = state.exits.flatMap((exit): readonly Departure[] => {
    const desk = deskOf(exit);
    if (desk === null) return [];
    const next = cast.turns.find((turn) => turn.workerId === exit.workerId && turn.from > exit.at && turn.from <= at)?.figureId;
    return [{ ...exit, ...desk, takenBy: next ?? papers.find((paper) => paper.itemId === exit.itemId)?.holders[0] ?? null }];
  });
  const preparing = !state.paused && !state.ended && papers.every((paper) => paper.holders.length === 0) && papers.some((paper) => paper.state === STATION_STATES.waiting);
  const helpersHold = papers.some((paper) => paper.holders.some((holder) => holder !== coordinating?.figureId));
  const actors = cast.figures.map((figure): Actor => {
    const coordinates = coordinating?.figureId === figure.id;
    const helping = helpers.find(({ turn }) => turn.figureId === figure.id);
    const current = coordinates ? (coordinator?.itemId ?? null) : (helping?.worker.itemId ?? null);
    const held = currentLast(papers.filter((paper) => paper.holders.includes(figure.id)).map((paper) => paper.itemId), current);
    const slot = coordinates ? coordinating.slot : (helping?.turn.slot ?? null);
    const waits = coordinates && slot !== null && held.length === 0 && helpersHold && !state.paused;
    return {
      figureId: figure.id,
      workerId: coordinates ? COORDINATOR : (helping?.worker.id ?? null),
      coordinates,
      slot,
      papers: held,
      asleep: slot === null || (held.length === 0 && !(coordinates && preparing) && !waits) || (coordinates && state.paused),
      reads: coordinates ? preparing : helping !== undefined && READING_ROLES.has(helping.worker.role),
      waits,
    };
  });
  return { actors, papers, decisionIds: state.parked.map((decision) => decision.decisionId), notedBy: notersOf(state.parked, actors, papers, state.paused), departures, paused: state.paused };
};
