import { placeOf } from "@shared/agents/use-host-name";
import type { TimelineHelper, TimelineSeat } from "@contracts/timeline";
import { helpersIn, type NightEvent } from "../night";
import { TIMELINE_KINDS } from "@contracts/timeline";
import { SECOND_MS, byTime } from "@core/time";
import { modelColourOf, modelNameOf } from "@shared/models/models";
import { agentOfMoment, COORDINATOR, workerId } from "./replay";
import type { Expression } from "./scene/figure";
import { type SeatingHistory, seatingOf } from "./seating";

/** One agent of the shift: a model on its host. Two at work at once on one model are two figures. */
export interface Figure {
  readonly id: string;
  readonly host: string;
  /** The connection of the host it ran on; null when the records name none. */
  readonly connection: string | null;
  /** The model as a person names it; null when the records never named one. */
  readonly name: string | null;
  readonly colour: string;
  /** A subagent of the coordinator's own session, not a worker of its own. */
  readonly subagent: boolean;
  /** Its number among the figures of its model, when there are several; null for the only one. */
  readonly twin: number | null;
}

/** The character an agent worked as: its name, and the short mark shown beside it, empty for none. */
export interface CharacterTag {
  readonly name: string;
  readonly mark: string;
  /** How it shows on the floor, when the records say; private instructions never reach it. */
  readonly expression?: Expression | null;
}

/** A stretch of work as the records hold it, with its character as it is shown; those that name none have none. */
export type CastSeat = Omit<TimelineSeat, "character"> & { readonly character?: CharacterTag | null };

/** A stretch a figure worked: as the coordinator, or as one agent on one item. */
export interface Turn {
  readonly figureId: string;
  readonly workerId: string;
  /** Who it was in that stretch, whatever the character is called since. */
  readonly character: CharacterTag | null;
  readonly from: number;
  readonly to: number;
}

/** Everyone who worked a shift, and when each of them did. */
export interface Cast {
  readonly figures: readonly Figure[];
  readonly turns: readonly Turn[];
  /** The stretches of work the records hold, each at its item. */
  readonly seats: readonly CastSeat[];
  /** Where each of them sat, at every moment. */
  readonly seating: SeatingHistory;
  /** The agents noticed at work, the first to begin first. */
  readonly helpers: readonly TimelineHelper[];
}

type Agent = Pick<TimelineSeat, "host" | "connection" | "model"> & { readonly subagent?: boolean; readonly character?: CharacterTag | null };
interface Stretch {
  readonly workerId: string;
  readonly agent: Agent;
  readonly from: number;
  readonly to: number;
}

const UNKNOWN: Agent = { host: "", connection: null, model: "" };
/** A subagent is a figure of its own, apart from a worker of the same model. */
const keyOf = (agent: Agent): string => `${placeOf(agent)}/${modelNameOf(agent.model) ?? ""}${agent.subagent === true ? "/subagent" : ""}`;

/** The Coordinator's own stretches, at one item or at any, the first to begin first. */
export const coordinatorSeats = ({ seats }: Pick<Cast, "seats">, itemId?: string): readonly CastSeat[] =>
  seats.filter((seat) => seat.role === null && (itemId === undefined || seat.itemId === itemId)).sort((left, right) => left.from - right.from);

/** Who it is and the character it plays; another of either begins a new stretch. */
const partOf = (agent: Agent): string => JSON.stringify([keyOf(agent), agent.character?.name ?? null]);

/** The shift's own worker through the shift: a new stretch each time another model takes over. */
const coordinatorStretches = (seats: readonly CastSeat[], known: Agent): readonly Stretch[] => {
  const own = coordinatorSeats({ seats });
  const changes = own.filter((seat, index) => index === 0 || partOf(seat) !== partOf(own[index - 1] ?? seat));
  if (changes.length === 0) return [{ workerId: COORDINATOR, agent: known, from: -Infinity, to: Infinity }];
  return changes.map((seat, index) => ({
    workerId: COORDINATOR,
    agent: seat,
    from: index === 0 ? -Infinity : seat.from * SECOND_MS,
    to: (changes[index + 1]?.from ?? Infinity) * SECOND_MS,
  }));
};

/** The seats of the agents, by who sat there, so a long shift is not searched whole for each agent that joined. */
const seatsByWorker = (seats: readonly CastSeat[]): ReadonlyMap<string, readonly CastSeat[]> => {
  const byWorker = new Map<string, CastSeat[]>();
  for (const seat of seats) {
    if (seat.role === null) continue;
    const id = workerId(seat.role, seat.number, seat.itemId);
    const known = byWorker.get(id);
    if (known === undefined) byWorker.set(id, [seat]);
    else known.push(seat);
  }
  return byWorker;
};

/** The agent an agent was: of its `own` seats, the one that began nearest to when it joined. */
const agentIn = (own: readonly CastSeat[] | undefined, at: number): Agent =>
  (own ?? []).reduce<CastSeat | null>((best, seat) => (best === null || Math.abs(seat.from * SECOND_MS - at) < Math.abs(best.from * SECOND_MS - at) ? seat : best), null) ?? UNKNOWN;

const noticedAgent = ({ host, model, subagent }: TimelineHelper): Agent => ({ host, connection: null, model: model ?? "", subagent });

const helperStretches = (events: readonly NightEvent[], seats: readonly CastSeat[]): readonly Stretch[] => {
  const open = new Map<string, Omit<Stretch, "to">>();
  const closed: Stretch[] = [];
  const byWorker = seatsByWorker(seats);
  for (const event of events) {
    const id = agentOfMoment(event)?.id;
    if (id === undefined) continue;
    const at = Date.parse(event.at);
    const begun = open.get(id);
    if (event.kind === TIMELINE_KINDS.agentJoined && begun === undefined) open.set(id, { workerId: id, agent: event.helper === undefined ? agentIn(byWorker.get(id), at) : noticedAgent(event.helper), from: at });
    if (event.kind === TIMELINE_KINDS.agentEnded && begun !== undefined) {
      closed.push({ ...begun, to: at });
      open.delete(id);
    }
  }
  return [...closed, ...[...open.values()].map((stretch) => ({ ...stretch, to: Infinity }))];
};

/**
 * Who worked the shift. Each stretch of work goes to a figure of its model that is free, so a model
 * that comes back is the same figure, and an agent is never two.
 */
export const castOf = (events: readonly NightEvent[], seats: readonly CastSeat[], coordinator: Agent = UNKNOWN): Cast => {
  const ordered = [...events].sort(byTime);
  const stretches = [...coordinatorStretches(seats, coordinator), ...helperStretches(ordered, seats)].sort((left, right) => (left.from === right.from ? left.workerId.localeCompare(right.workerId) : left.from - right.from));
  const figures: Figure[] = [];
  const busyUntil = new Map<string, number>();
  const turns = stretches.map((stretch): Turn => {
    const prefix = `${keyOf(stretch.agent)}#`;
    let figure = figures.find((candidate) => candidate.id.startsWith(prefix) && (busyUntil.get(candidate.id) ?? -Infinity) <= stretch.from);
    if (figure === undefined) {
      const alike = figures.filter((candidate) => candidate.id.startsWith(prefix)).length;
      figure = { id: `${prefix}${String(alike + 1)}`, host: stretch.agent.host, connection: stretch.agent.connection, name: modelNameOf(stretch.agent.model), colour: modelColourOf(stretch.agent.model), subagent: stretch.agent.subagent === true, twin: null };
      figures.push(figure);
    }
    busyUntil.set(figure.id, stretch.to);
    return { figureId: figure.id, workerId: stretch.workerId, character: stretch.agent.character ?? null, from: stretch.from, to: stretch.to };
  });
  const twins = figures.map((figure) => {
    const alike = figures.filter((other) => other.host === figure.host && other.name === figure.name && other.subagent === figure.subagent);
    return alike.length < 2 ? figure : { ...figure, twin: alike.indexOf(figure) + 1 };
  });
  return { figures: twins, turns, seats, seating: seatingOf(ordered), helpers: helpersIn(ordered) };
};
