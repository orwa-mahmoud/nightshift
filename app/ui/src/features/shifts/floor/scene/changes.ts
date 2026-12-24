/** What changed on the floor between two moments, as what each figure has to do about it. */
import { STATION_STATES } from "../replay";
import type { DeskSeat, StandingDesk } from "../seating";
import type { Paper, Stage } from "../stage";
import { workplacesOf } from "./plan";

const isClosed = (paper: Paper): boolean => paper.state === STATION_STATES.done || paper.state === STATION_STATES.stopped;

/** What a figure has to fetch and bring when the floor changes. */
export interface Trip {
  /** Papers to hang back on the board, ticked when they are done. */
  readonly hang: string[];
  /** Papers to take from the board to the item's desk. */
  readonly take: string[];
  /** Of the papers it hangs, those it closes as the coordinator: it stamps them first. */
  readonly stamp: string[];
}

export const NO_TRIP: Trip = { hang: [], take: [], stamp: [] };

/** Writes down what each figure has to do, under the figure. */
class Trips {
  readonly all = new Map<string, Trip>();
  readonly #coordinator: string | undefined;

  constructor(private readonly now: Stage) {
    this.#coordinator = now.actors.find((actor) => actor.coordinates)?.figureId;
  }

  #of(figureId: string): Trip {
    const trip = this.all.get(figureId) ?? { hang: [], take: [], stamp: [] };
    this.all.set(figureId, trip);
    return trip;
  }

  /** What becomes of one item's paper between the two moments. While its desk stands it lies there, whoever works it. */
  follow(was: Paper, paper: Paper): void {
    if (paper.left !== null) return;
    const [first] = paper.holders;
    if (first === undefined) this.#handBack(was, paper);
    else if (was.holders.length === 0 && was.left === null && this.now.desks.some((desk) => desk.itemId === paper.itemId)) this.#of(first).take.push(paper.itemId);
  }

  /** Nobody has it any more: the last who did hangs it up, and the coordinator stamps the ones it closes itself. */
  #handBack(was: Paper, paper: Paper): void {
    const closes = isClosed(paper) && !isClosed(was);
    const by = was.holders.at(-1) ?? (closes ? this.#coordinator : undefined);
    if (by === undefined) return;
    this.#of(by).hang.push(paper.itemId);
    if (closes && by === this.#coordinator) this.#of(by).stamp.push(paper.itemId);
  }
}

/** Every change of hands between two moments, as what each figure has to do about it. */
export const tripsBetween = (before: Stage, now: Stage): ReadonlyMap<string, Trip> => {
  const trips = new Trips(now);
  const previous = new Map(before.papers.map((paper) => [paper.itemId, paper]));
  for (const paper of now.papers) {
    const was = previous.get(paper.itemId);
    if (was !== undefined) trips.follow(was, paper);
  }
  return trips.all;
};

export const sameChair = (one: DeskSeat | null, other: DeskSeat | null): boolean => one?.deskId === other?.deskId && one?.side === other?.side && one?.index === other?.index;

/** A moment as it was before any desk but the `known` ones came into the room: whoever sits at another has yet to bring it. */
export const beforeDesks = (stage: Stage, known: ReadonlyMap<string, unknown>): Stage => ({
  ...stage,
  desks: stage.desks.filter(({ id }) => known.has(id)),
  actors: stage.actors.map((actor) => (actor.seat === null || known.has(actor.seat.deskId) ? actor : { ...actor, seat: null, asleep: true })),
});

/** The desks that go from one item to another with this change, by the new one: nobody sat there any more, and they stay where they stand. */
export const handedOn = (before: Stage, now: Stage): ReadonlyMap<string, string> => new Map(now.desks.flatMap((desk) => {
  const was = before.desks.find((known) => known.place === desk.place);
  return was === undefined || was.id === desk.id || before.actors.some((actor) => actor.seat?.deskId === was.id) ? [] : [[desk.id, was.id] as const];
}));

/** The desks that came with this change and are rolled in, by the figure that does: the first to sit there, if it comes from the bench. */
export const rolledIn = (before: Stage, now: Stage, handed: ReadonlyMap<string, string>): ReadonlyMap<string, StandingDesk> => {
  const rolls = new Map<string, StandingDesk>();
  for (const desk of now.desks) {
    if (workplacesOf(desk) > 1 || handed.has(desk.id) || before.desks.some((known) => known.id === desk.id)) continue;
    const first = now.actors.find((actor) => actor.seat?.deskId === desk.id);
    if (first !== undefined && before.actors.find((actor) => actor.figureId === first.figureId)?.seat === null) rolls.set(first.figureId, desk);
  }
  return rolls;
};
