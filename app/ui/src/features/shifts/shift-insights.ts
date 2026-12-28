import { placeOf } from "@shared/agents/use-host-name";
import type { ShiftDetail, ShiftModel, ShiftSummary, TokenCount } from "@contracts/shifts";
import { SHIFT_STATES } from "@contracts/shifts";
import type { TimelineEvent, TimelineResponse } from "@contracts/timeline";
import { TIMELINE_KINDS } from "@contracts/timeline";
import { parseRecordTime } from "@core/format";
import { modelColourOf, modelNameOf } from "@shared/models/models";
import { SECOND_MS, isoOf } from "@core/time";
import { placeInList } from "@shared/shifts/standing";


/** How a shift's night went, read from its timeline. */
export interface ShiftPace {
  readonly startAt: string | null;
  readonly endAt: string | null;
  /** From the first moment to clock-out, or to now while it runs. */
  readonly tookSeconds: number | null;
  /** Every item's own time added up: how long the items would have taken one after another. */
  readonly oneAfterAnotherSeconds: number | null;
  /** The most items being worked at the same moment. */
  readonly peak: number;
  /** Items started and not yet done or stopped, each with the moment it started. */
  readonly workingSince: ReadonlyMap<string, string>;
  readonly decisionsParked: number;
  readonly decisionsAnswered: number;
}

const STARTS = new Set<string>([TIMELINE_KINDS.itemStarted, TIMELINE_KINDS.agentJoined]);
/** An item's own time ends when it is done, or when it is stopped without being done. */
const ENDS = new Set<string>([TIMELINE_KINDS.itemFinished, TIMELINE_KINDS.itemStopped]);

interface Moment {
  readonly event: TimelineEvent;
  readonly ms: number;
}

const momentsOf = (events: readonly TimelineEvent[]): readonly Moment[] =>
  events
    .map((event) => ({ event, ms: parseRecordTime(event.at).getTime() }))
    .filter((moment) => !Number.isNaN(moment.ms))
    .toSorted((left, right) => left.ms - right.ms);

/** The most intervals open at one instant. */
const peakOf = (intervals: readonly (readonly [number, number])[]): number => {
  const edges = intervals.flatMap(([from, to]) => [[from, 1] as const, [to, -1] as const]).toSorted((left, right) => left[0] - right[0] || left[1] - right[1]);
  let open = 0;
  let peak = 0;
  for (const [, step] of edges) {
    open += step;
    peak = Math.max(peak, open);
  }
  return peak;
};

/** The shift's decisions as the server counted them from its records; an answer with no recorded time has no event, so events cannot count them. */
export type DecisionCounts = TimelineResponse["decisions"];

/**
 * The shift's own moments. A person's answer may come days later, and a question parked while the plan was
 * written came before the shift: neither is the shift at work. A shift whose only moments are questions keeps them.
 */
const workOf = (moments: readonly Moment[]): readonly Moment[] => {
  const own = moments.filter((moment) => moment.event.kind !== TIMELINE_KINDS.decisionAnswered);
  const start = own.findIndex((moment) => moment.event.kind !== TIMELINE_KINDS.decisionParked);
  return start === -1 ? own : own.slice(start);
};

/** The time a shift was on, stretch by stretch: each runs from its first moment to its clock-out, and the gap before a resumed stretch is not counted. */
const stretchesMs = (work: readonly Moment[], endMs: number | undefined): number => {
  let total = 0;
  let from: number | undefined;
  for (const { event, ms } of work) {
    from ??= ms;
    if (event.kind === TIMELINE_KINDS.clockOut) {
      total += ms - from;
      from = undefined;
    }
  }
  return from === undefined || endMs === undefined ? total : total + endMs - from;
};

/** The moments a shift nobody ended is counted to: its own time, and the time of the items it has in hand. */
interface CountedTo {
  readonly shift: number;
  readonly items: number;
}

/**
 * To when a shift nobody ended counts; null for any other. Its items stop where its work did, as in a usage
 * limit. The wait is part of the shift itself, until whoever worked it is gone.
 */
export const countedTo = (shift: Pick<ShiftSummary, "state" | "gone" | "idleSince">, now: number): CountedTo | null => {
  if (shift.state !== SHIFT_STATES.armed) return null;
  const items = shift.idleSince === undefined ? now : Date.parse(shift.idleSince);
  return { shift: shift.gone === undefined ? now : items, items };
};

/** How a shift went. `until` says to when one nobody ended is counted. */
export const paceOf = (events: readonly TimelineEvent[], decisions: DecisionCounts, until: CountedTo | null = null): ShiftPace => {
  const moments = momentsOf(events);
  const opened = new Map<string, number>();
  const startedAt = new Map<string, string>();
  const intervals: (readonly [number, number])[] = [];
  const itemSeconds = new Map<string, number>();
  for (const { event, ms } of moments) {
    if (event.itemId === null) continue;
    if (STARTS.has(event.kind) && !opened.has(event.itemId)) {
      opened.set(event.itemId, ms);
      startedAt.set(event.itemId, event.at);
    }
    const from = opened.get(event.itemId);
    if (ENDS.has(event.kind) && from !== undefined) {
      intervals.push([from, ms]);
      itemSeconds.set(event.itemId, (itemSeconds.get(event.itemId) ?? 0) + (ms - from) / SECOND_MS);
      opened.delete(event.itemId);
    }
  }
  const work = workOf(moments);
  const first = work.at(0) ?? moments.at(0);
  const last = work.at(-1) ?? moments.at(-1);
  const on = last?.event.kind === TIMELINE_KINDS.clockOut ? null : until;
  const inHand = on === null ? [] : [...opened.values()].filter((from) => from < on.items).map((from) => [from, on.items] as const);
  const oneAfterAnother = [...itemSeconds.values(), ...inHand.map(([from, to]) => (to - from) / SECOND_MS)].reduce((sum, seconds) => sum + seconds, 0);
  const worked = [...intervals, ...inHand];
  return {
    startAt: first?.event.at ?? null,
    endAt: last?.event.at ?? null,
    tookSeconds: first === undefined || last === undefined ? null : stretchesMs(work, Math.max(last.ms, on?.shift ?? last.ms)) / SECOND_MS,
    oneAfterAnotherSeconds: worked.length === 0 ? null : oneAfterAnother,
    peak: peakOf(worked),
    workingSince: new Map([...opened.keys()].flatMap((itemId) => { const at = startedAt.get(itemId); return at === undefined ? [] : [[itemId, at] as const]; })),
    decisionsParked: decisions.parked,
    decisionsAnswered: decisions.answered,
  };
};

/** The moments of one agent: its own, and the answers to what it parked. */
export const momentsOfAgent = (events: readonly TimelineEvent[], agent: Pick<ShiftSummary, "role" | "number" | "itemId">): readonly TimelineEvent[] => {
  const own = events.filter((event) => event.role === agent.role && event.number === agent.number && event.itemId === agent.itemId);
  const parked = new Set(own.flatMap((event) => (event.kind === TIMELINE_KINDS.decisionParked && event.decisionId !== null ? [event.decisionId] : [])));
  return events.filter((event) => own.includes(event) || (event.kind === TIMELINE_KINDS.decisionAnswered && event.decisionId !== null && parked.has(event.decisionId)));
};

/**
 * How one agent's own work went, from its own moments: each time it joined until it ended, or until `now`
 * while it works. Records that tell no moment of it leave its sessions' time.
 */
export const paceOfAgent = (own: readonly TimelineEvent[], agent: Pick<ShiftSummary, "state" | "gone" | "time">, now: number): ShiftPace => {
  const moments = momentsOf(own).filter(({ event }) => event.kind !== TIMELINE_KINDS.decisionAnswered);
  let total = 0;
  let from: number | undefined;
  for (const { event, ms } of moments) {
    if (event.kind === TIMELINE_KINDS.agentEnded && from !== undefined) {
      total += ms - from;
      from = undefined;
    } else if (event.kind === TIMELINE_KINDS.agentJoined) from ??= ms;
  }
  const last = moments.at(-1);
  const works = agent.state === SHIFT_STATES.armed && agent.gone === undefined;
  const until = works ? Math.max(now, last?.ms ?? now) : last?.ms;
  if (from !== undefined && until !== undefined) total += until - from;
  const count = (kind: TimelineEvent["kind"]) => own.filter((event) => event.kind === kind).length;
  return {
    startAt: moments[0]?.event.at ?? null,
    endAt: works && last !== undefined ? isoOf(until ?? last.ms) : (last?.event.at ?? null),
    tookSeconds: moments.length === 0 ? agent.time.workingSeconds : total / SECOND_MS,
    oneAfterAnotherSeconds: null,
    peak: 0,
    workingSince: new Map(),
    decisionsParked: count(TIMELINE_KINDS.decisionParked),
    decisionsAnswered: count(TIMELINE_KINDS.decisionAnswered),
  };
};

/** A shift no agent has worked yet: never started and no working time on record. Its only events are the person's own. */
export const neverWorked = (shift: ShiftDetail): boolean => shift.state === SHIFT_STATES.notArmed && shift.time.workingSeconds === 0;

/** The groups that did some work: a coordinator with no model, no time and no output has not worked yet. */
export const workersOf = (shift: ShiftDetail): readonly CrewGroup[] => crewOf(shift).filter((group) => group.name !== null || group.seconds > 0 || group.output > 0);

/** One kind of worker in a shift: the coordinator, or the agents that ran one model. */
interface CrewGroup {
  readonly key: string;
  /** Null when the records never named the model. */
  readonly name: string | null;
  readonly colour: string;
  readonly hosts: readonly string[];
  /** How many agents it was; zero for the coordinator. */
  readonly agents: number;
  readonly seconds: number;
  readonly output: number;
}

const modelKey = (model: ShiftModel): string => `${placeOf(model)}/${model.model}`;
const NO_MODEL_COLOUR = modelColourOf("");

const namesOf = (models: readonly ShiftModel[]): string | null => {
  const names = [...new Set(models.map((model) => modelNameOf(model.model)).filter((name) => name !== null))];
  return names.length === 0 ? null : names.join(" + ");
};

/** The models the Coordinator itself worked on: the shift's own, without those only its agents used. */
export const coordinatorModels = (shift: ShiftDetail): readonly ShiftModel[] => {
  const agentModels = new Set(shift.agents.flatMap((agent) => agent.models.map(modelKey)));
  const ownModels = shift.models.filter((model) => !agentModels.has(modelKey(model)));
  return ownModels.length === 0 ? shift.models : ownModels;
};

/**
 * Who worked a shift, the coordinator first. A shift's own time counts its agents' sessions too, so the
 * coordinator's share is what is left once the agents' own time is taken out.
 */
export const crewOf = (shift: ShiftDetail): readonly CrewGroup[] => {
  const ownModels = coordinatorModels(shift);
  const agentSeconds = shift.agents.reduce((sum, agent) => sum + agent.time.workingSeconds, 0);
  const coordinator: CrewGroup = {
    key: "coordinator",
    name: namesOf(ownModels),
    colour: ownModels[0] === undefined ? NO_MODEL_COLOUR : modelColourOf(ownModels[0].model),
    hosts: [...new Set(ownModels.map(placeOf))],
    agents: 0,
    seconds: Math.max(0, shift.time.workingSeconds - agentSeconds),
    output: shift.tokens.output,
  };
  const groups = new Map<string, { name: string | null; colour: string; hosts: Set<string>; agents: number; seconds: number; output: number }>();
  for (const agent of shift.agents) {
    const name = namesOf(agent.models);
    const seen = groups.get(name ?? "");
    if (seen === undefined) {
      groups.set(name ?? "", {
        name,
        colour: agent.models[0] === undefined ? NO_MODEL_COLOUR : modelColourOf(agent.models[0].model),
        hosts: new Set(agent.models.map(placeOf)),
        agents: 1,
        seconds: agent.time.workingSeconds,
        output: agent.tokens.output,
      });
      continue;
    }
    for (const model of agent.models) seen.hosts.add(placeOf(model));
    seen.agents += 1;
    seen.seconds += agent.time.workingSeconds;
    seen.output += agent.tokens.output;
  }
  return [coordinator, ...[...groups].map(([key, group]) => ({ key: `agents-${key}`, ...group, hosts: [...group.hosts] }))];
};

const addTokens = (left: TokenCount, right: TokenCount): TokenCount => ({
  input: left.input + right.input,
  cacheWrite: left.cacheWrite + right.cacheWrite,
  cacheRead: left.cacheRead + right.cacheRead,
  output: left.output + right.output,
  reasoning: left.reasoning + right.reasoning,
});

/** A shift as a whole: its own tokens and models with its agents'. Its time already counts theirs. */
export const withAgents = (shift: ShiftSummary, all: readonly ShiftSummary[]): ShiftSummary => {
  const agents = all.filter((each) => each.parentId === shift.id);
  const models = new Map(shift.models.map((model) => [modelKey(model), model]));
  for (const agent of agents) for (const model of agent.models) models.set(modelKey(model), model);
  return { ...shift, tokens: agents.reduce((sum, agent) => addTokens(sum, agent.tokens), shift.tokens), models: [...models.values()] };
};

/** Orders shifts by name, the newest first: the tenth shift of a day comes before its second. */
export const newestNameFirst = (left: string, right: string): number => right.localeCompare(left, undefined, { numeric: true });

/** The shifts that are not filed, as a person looks for them: by how they stand, then the newest name first. */
export const byStanding = (shifts: readonly ShiftSummary[]): ShiftSummary[] =>
  [...shifts].sort((left, right) => placeInList(left) - placeInList(right) || newestNameFirst(left.id, right.id));
