import { LEAVE_REASONS } from "@contracts/timeline";
import { plainWords } from "@shared/markdown/parse";
import type { Cast, CharacterTag } from "./cast";
import type { Exit, FloorState, FloorStation, ParkedDecision, StationState, WorkerRole } from "./replay";
import { COORDINATOR, HELPER, IN_HAND, READING_ROLES, STATION_STATES, WORKER_STATES } from "./replay";
import { type Chair, type DeskSeat, seatingAt, SIDES, type StandingDesk } from "./seating";

/** One figure at a moment: on the bench, or at a desk with the papers it has in hand. */
export interface Actor {
  readonly figureId: string;
  /** Who it is in the shift just then; null on the bench. */
  readonly workerId: string | null;
  readonly coordinates: boolean;
  /** What it is there for; null on the bench. */
  readonly role: WorkerRole | null;
  /** The number of the candidate it builds, or its own as a judge; null for everyone else. */
  readonly number: number | null;
  /** The character it works as at this moment; null when the records name none. */
  readonly character: CharacterTag | null;
  /** Its chair; null on the bench. */
  readonly seat: DeskSeat | null;
  /** The items in its hands, the one it works on last. */
  readonly papers: readonly string[];
  readonly asleep: boolean;
  /** It reads its paper rather than types: it looks at work already done, or gets work ready to give out. */
  readonly reads: boolean;
  /** The coordinator with nothing in hand while its agents work: it waits on them. */
  readonly waits: boolean;
  /** It crashed at some moment before, so it wears a bandage from then on, at work and on the bench. */
  readonly bandaged: boolean;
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

/** The chair a figure got up from when it left its item, at the item's desk. */
interface Desertion {
  readonly figureId: string;
  readonly chair: Chair;
}

/** A figure that left its item before it was done, and who has taken it over since. */
export interface Departure extends Exit, Desertion {
  /** The figure that took the item over; null while nobody has. */
  readonly takenBy: string | null;
}

/** The workshop at one moment: who is where, and where each paper is. */
export interface Stage {
  readonly actors: readonly Actor[];
  /** The desks that stand: the coordinator's own, and one for each item in hand, shared by everyone on it. */
  readonly desks: readonly StandingDesk[];
  readonly papers: readonly Paper[];
  /** Every decision waiting for the owner, at an item or not, in the order they were parked: the notes on the decisions board. */
  readonly decisionIds: readonly string[];
  /**
   * Who pins each decision's note up, by its id: the agent the parking moment names, else whoever has
   * its item in hand, else the coordinator as messenger. A decision with nobody at a desk to bring it has none.
   */
  readonly notedBy: ReadonlyMap<string, string>;
  /** Everyone who left an item before it was done, in order. */
  readonly departures: readonly Departure[];
  /** Nobody works just now: it waits out a usage limit, or it is paused. */
  readonly paused: boolean;
}

/** The item a worker is on goes last: the one its screen shows. */
const currentLast = (papers: readonly string[], current: string | null): readonly string[] => (current !== null && papers.includes(current) ? [...papers.filter((id) => id !== current), current] : papers);

/** Who brings each parked decision to the board, of those at a desk at this moment. */
const notersOf = (parked: readonly ParkedDecision[], actors: readonly Actor[], papers: readonly Paper[], paused: boolean): ReadonlyMap<string, string> => {
  const atDesk = actors.filter((actor) => actor.seat !== null);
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
 * Places everyone for the floor as it stood at `at`. An agent has the paper of its item; the
 * coordinator has every other paper in hand; the rest hang on the board. Whoever has no part in the
 * shift just then sleeps on the bench. A coordinator with nothing in hand reads while nobody else has
 * anything either, as it gets the work ready to give out, and waits on its agents while they work.
 */
export const stageAt = (state: FloorState, cast: Cast, at: number): Stage => {
  const turnOf = (workerId: string) => cast.turns.findLast((turn) => turn.workerId === workerId && turn.from <= at);
  const coordinator = state.workers.find((worker) => worker.id === COORDINATOR && worker.state !== WORKER_STATES.away);
  const coordinating = coordinator === undefined ? undefined : turnOf(COORDINATOR);
  const helpers = state.workers.filter((worker) => worker.id !== COORDINATOR).flatMap((worker) => {
    const turn = turnOf(worker.id);
    return turn === undefined ? [] : [{ worker, turn }];
  });
  const seating = seatingAt(cast.seating, at);
  /** The chair a worker had when it left. */
  const chairOf = (exit: Exit): Desertion | null => {
    const turn = cast.turns.findLast((each) => each.workerId === exit.workerId && each.from <= exit.at);
    if (turn === undefined) return null;
    const desk = seatingAt(cast.seating, exit.at).desks.find((each) => each.itemId === exit.itemId);
    const chair = desk?.chairs.get(exit.workerId) ?? { side: SIDES.near, index: 0 };
    return { figureId: turn.figureId, chair };
  };
  const holdersOf = (station: FloorStation): readonly string[] => {
    if (!IN_HAND.has(station.state) || station.left !== null) return [];
    const here = helpers.filter(({ worker }) => worker.itemId === station.itemId);
    const figuresOf = (areHelpers: boolean) => here.filter(({ worker }) => (worker.role === HELPER) === areHelpers).map(({ turn }) => turn.figureId);
    const [own, guests] = [figuresOf(false), figuresOf(true)];
    // The coordinator keeps an item it lets somebody help with; one only a helper is at was never its own.
    const leads = own.length === 0 && coordinating !== undefined && (station.tries > 0 || guests.length === 0);
    return [...own, ...(leads ? [coordinating.figureId] : []), ...guests];
  };
  const numberOf = new Map(state.stations.map((station) => [station.itemId, station.number]));
  const papers = state.stations.map((station): Paper => ({
    itemId: station.itemId,
    number: station.number,
    title: plainWords(station.title),
    state: station.state,
    failed: station.failed,
    decisionIds: station.decisionIds,
    after: station.waitingOn.flatMap((id) => numberOf.get(id) ?? []),
    holders: holdersOf(station),
    left: station.left === null ? null : chairOf(station.left),
  }));
  const departures = state.exits.flatMap((exit): readonly Departure[] => {
    const desertion = chairOf(exit);
    if (desertion === null) return [];
    const next = cast.turns.find((turn) => turn.workerId === exit.workerId && turn.from > exit.at && turn.from <= at)?.figureId;
    return [{ ...exit, ...desertion, takenBy: next ?? papers.find((paper) => paper.itemId === exit.itemId)?.holders[0] ?? null }];
  });
  const rests = state.pause !== null;
  const paused = state.paused || rests;
  const preparing = !paused && !state.ended && papers.every((paper) => paper.holders.length === 0) && papers.some((paper) => paper.state === STATION_STATES.waiting);
  const helpersHold = helpers.some(({ worker }) => worker.role === HELPER) || papers.some((paper) => paper.holders.some((holder) => holder !== coordinating?.figureId));
  const actors = cast.figures.map((figure): Actor => {
    const coordinates = coordinating?.figureId === figure.id;
    const helping = helpers.find(({ turn }) => turn.figureId === figure.id);
    const worker = coordinates ? coordinator : helping?.worker;
    const seat = (worker === undefined ? undefined : seating.seats.get(worker.id)) ?? null;
    const current = seat?.deskId ?? null;
    const held = currentLast(papers.filter((paper) => paper.holders.includes(figure.id)).map((paper) => paper.itemId), current);
    const waits = coordinates && seat !== null && held.length === 0 && helpersHold && !paused;
    return {
      figureId: figure.id,
      workerId: worker?.id ?? null,
      coordinates,
      role: worker?.role ?? null,
      number: worker?.number ?? null,
      character: (coordinates ? coordinating : helping?.turn)?.character ?? null,
      seat,
      papers: held,
      asleep: rests || state.ended || seat === null || (held.length === 0 && !(coordinates && preparing) && !waits && worker?.role !== HELPER) || (coordinates && state.paused),
      reads: coordinates ? preparing : helping !== undefined && READING_ROLES.has(helping.worker.role),
      waits,
      bandaged: departures.some(({ figureId, reason }) => figureId === figure.id && reason === LEAVE_REASONS.crashed),
    };
  });
  return { actors, desks: seating.desks, papers, decisionIds: state.parked.map((decision) => decision.decisionId), notedBy: notersOf(state.parked, actors, papers, paused), departures, paused };
};
