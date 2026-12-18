import type { TimelineEvent, TimelineSeat } from "@contracts/timeline";
import { TIMELINE_KINDS } from "@contracts/timeline";
import { RUN_ROLES } from "@contracts/runs";
import { SECOND_MS } from "@core/time";
import { modelColourOf, modelNameOf } from "@shared/models/models";
import { COORDINATOR, workerId } from "./replay";

/** One agent of the shift: a model on its host. Two at work at once on one model are two figures. */
export interface Figure {
  readonly id: string;
  readonly host: string;
  /** The model as a person names it; null when the records never named one. */
  readonly name: string | null;
  readonly colour: string;
  /** A subagent of the coordinator's own session, not a worker of its own. */
  readonly subagent: boolean;
  /** Its number among the figures of its model, when there are several; null for the only one. */
  readonly twin: number | null;
}

/** A stretch a figure worked: as the coordinator, or as one helper on one item. */
export interface Turn {
  readonly figureId: string;
  readonly workerId: string;
  /** The place its desk stands in; the coordinator's is the first. */
  readonly slot: number;
  readonly from: number;
  readonly to: number;
}

/** Everyone who worked a shift, and when each of them did. */
export interface Cast {
  readonly figures: readonly Figure[];
  readonly turns: readonly Turn[];
  /** The most desks that stood at once. */
  readonly slots: number;
}

type Agent = Pick<TimelineSeat, "host" | "model"> & { readonly subagent?: boolean };
interface Stretch {
  readonly workerId: string;
  readonly agent: Agent;
  /** The item a helper works; null for the coordinator. */
  readonly itemId: string | null;
  readonly from: number;
  readonly to: number;
  /** How long its desk keeps its place after that: until somebody takes over the item it left there. */
  readonly kept: number;
}

const UNKNOWN: Agent = { host: "", model: "" };
/** A subagent is a figure of its own, apart from a worker of the same model. */
const keyOf = (agent: Agent): string => `${agent.host}/${modelNameOf(agent.model) ?? ""}${agent.subagent === true ? "/subagent" : ""}`;

/** The shift's own worker through the run: a new stretch each time another model takes over. */
const coordinatorStretches = (seats: readonly TimelineSeat[], known: Agent): readonly Stretch[] => {
  // A stretch that names only the agent is the run's own model on it.
  const own = seats.filter((seat) => seat.role === null).map((seat) => (seat.model === "" && seat.host === known.host ? { ...seat, model: known.model } : seat)).sort((left, right) => left.from - right.from);
  const changes = own.filter((seat, index) => index === 0 || keyOf(seat) !== keyOf(own[index - 1] ?? seat));
  if (changes.length === 0) return [{ workerId: COORDINATOR, agent: known, itemId: null, from: -Infinity, to: Infinity, kept: Infinity }];
  return changes.map((seat, index) => ({
    workerId: COORDINATOR,
    agent: seat,
    itemId: null,
    from: index === 0 ? -Infinity : seat.from * SECOND_MS,
    to: (changes[index + 1]?.from ?? Infinity) * SECOND_MS,
    kept: Infinity,
  }));
};

/** The agent a helper was: the seat of its role on its item that began nearest to when it joined. */
const helperAgent = (seats: readonly TimelineSeat[], event: TimelineEvent, at: number): Agent =>
  seats
    .filter((seat) => seat.role === (event.role ?? RUN_ROLES.helper) && seat.lane === event.lane && seat.itemId === event.itemId)
    .reduce<TimelineSeat | null>((best, seat) => (best === null || Math.abs(seat.from * SECOND_MS - at) < Math.abs(best.from * SECOND_MS - at) ? seat : best), null) ?? UNKNOWN;

/** Moments after which a paper left on a desk is in somebody's hands, or closed. */
const TAKEN: ReadonlySet<TimelineEvent["kind"]> = new Set([TIMELINE_KINDS.helperJoined, TIMELINE_KINDS.itemFinished, TIMELINE_KINDS.itemStopped]);

const helperStretches = (events: readonly TimelineEvent[], seats: readonly TimelineSeat[]): readonly Stretch[] => {
  const open = new Map<string, Omit<Stretch, "to" | "kept">>();
  /** When somebody has the item after `at`: the next helper on it, or the end of the item. */
  const takenAfter = (itemId: string, at: number): number => {
    const next = events.find((event) => event.itemId === itemId && TAKEN.has(event.kind) && Date.parse(event.at) > at);
    return next === undefined ? Infinity : Date.parse(next.at);
  };
  const closed: Stretch[] = [];
  for (const event of events) {
    if (event.itemId === null) continue;
    const id = workerId(event.role ?? RUN_ROLES.helper, event.lane, event.itemId);
    const at = Date.parse(event.at);
    const begun = open.get(id);
    if (event.kind === TIMELINE_KINDS.helperJoined && begun === undefined) open.set(id, { workerId: id, agent: helperAgent(seats, event, at), itemId: event.itemId, from: at });
    if (event.kind === TIMELINE_KINDS.helperEnded && begun !== undefined) {
      closed.push({ ...begun, to: at, kept: event.left === null ? at : takenAfter(event.itemId, at) });
      open.delete(id);
    }
  }
  return [...closed, ...[...open.values()].map((stretch) => ({ ...stretch, to: Infinity, kept: Infinity }))];
};

/**
 * Who worked the shift. Each stretch of work goes to a figure of its model that is free, so a model
 * that comes back is the same figure. A helper's desk stands where the last one on its item stood, so
 * whoever takes over sits down there, else in the first free place.
 */
export const castOf = (events: readonly TimelineEvent[], seats: readonly TimelineSeat[], coordinator: Agent = UNKNOWN): Cast => {
  const ordered = [...events].sort((left, right) => Date.parse(left.at) - Date.parse(right.at));
  const stretches = [...coordinatorStretches(seats, coordinator), ...helperStretches(ordered, seats)].sort((left, right) => left.from - right.from);
  const figures: Figure[] = [];
  const busyUntil = new Map<string, number>();
  const slotUntil: number[] = [Infinity];
  const slotOf = new Map<string, number>();
  /** The item last worked at each place. */
  const holder: (string | undefined)[] = [];
  /** When the last helper on an item got up from its desk. */
  const freedAt = new Map<string, number>();
  const turns = stretches.map((stretch): Turn => {
    const prefix = `${keyOf(stretch.agent)}#`;
    let figure = figures.find((candidate) => candidate.id.startsWith(prefix) && (busyUntil.get(candidate.id) ?? -Infinity) <= stretch.from);
    if (figure === undefined) {
      const alike = figures.filter((candidate) => candidate.id.startsWith(prefix)).length;
      figure = { id: `${prefix}${String(alike + 1)}`, host: stretch.agent.host, name: modelNameOf(stretch.agent.model), colour: modelColourOf(stretch.agent.model), subagent: stretch.agent.subagent === true, twin: null };
      figures.push(figure);
    }
    busyUntil.set(figure.id, stretch.to);
    let slot = 0;
    if (stretch.workerId !== COORDINATOR) {
      const last = slotOf.get(stretch.itemId ?? "");
      const free = last !== undefined && (freedAt.get(stretch.itemId ?? "") ?? Infinity) <= stretch.from && holder[last] === stretch.itemId ? last : slotUntil.findIndex((until) => until <= stretch.from);
      slot = free === -1 ? slotUntil.length : free;
      slotUntil[slot] = stretch.kept;
      if (stretch.itemId !== null) {
        slotOf.set(stretch.itemId, slot);
        holder[slot] = stretch.itemId;
        freedAt.set(stretch.itemId, stretch.to);
      }
    }
    return { figureId: figure.id, workerId: stretch.workerId, slot, from: stretch.from, to: stretch.to };
  });
  const twins = figures.map((figure) => {
    const alike = figures.filter((other) => other.host === figure.host && other.name === figure.name && other.subagent === figure.subagent);
    return alike.length < 2 ? figure : { ...figure, twin: alike.indexOf(figure) + 1 };
  });
  return { figures: twins, turns, slots: slotUntil.length };
};
