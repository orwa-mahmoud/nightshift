import { placeOf } from "@shared/agents/use-host-name";
import type { ShiftDetail, ShiftModel, ShiftSummary, TokenCount } from "@contracts/shifts";
import { SHIFT_STATES } from "@contracts/shifts";
import type { TimelineHelper } from "@contracts/timeline";
import { agentOfMoment } from "./floor/replay";
import type { NightEvent } from "./night";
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
  /** The items somebody is at, each with the moment that work on it began. */
  readonly workingSince: ReadonlyMap<string, string>;
  /** Every item begun and not yet done or stopped, whether or not somebody is at it. */
  readonly begun: ReadonlySet<string>;
}

/** An item's own time ends when it is done, or when it is stopped without being done. */
const ENDS = new Set<string>([TIMELINE_KINDS.itemFinished, TIMELINE_KINDS.itemStopped]);

interface Moment {
  readonly event: NightEvent;
  readonly ms: number;
}

const momentsOf = (events: readonly NightEvent[]): readonly Moment[] =>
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

/** A stretch in which an item was worked, in milliseconds. */
type Worked = readonly [from: number, to: number];

/**
 * When each item was worked, from its moments in order. One that agents worked is worked while any of them
 * is at it, and while it is the one the Coordinator took up last; once neither holds its time stops, done
 * or not. One whose records name no agent is worked from its start until it closes.
 */
class ItemClock {
  readonly done: { readonly itemId: string; readonly worked: Worked }[] = [];
  readonly open = new Map<string, Moment>();
  readonly begun = new Set<string>();
  readonly #agents = new Map<string, Set<string>>();
  #lead: string | null = null;

  see(moment: Moment): void {
    const { event, ms } = moment;
    const { itemId, kind } = event;
    if (itemId === null) return;
    const agent = agentOfMoment(event)?.id ?? "";
    if (kind === TIMELINE_KINDS.itemStarted) {
      const before = this.#lead;
      this.#lead = itemId;
      this.#begin(itemId, moment);
      if (before !== null && this.#agents.has(before)) this.#settle(before, ms);
    } else if (kind === TIMELINE_KINDS.agentJoined) {
      this.#agents.set(itemId, (this.#agents.get(itemId) ?? new Set()).add(agent));
      this.#begin(itemId, moment);
    } else if (kind === TIMELINE_KINDS.agentEnded) {
      this.#agents.get(itemId)?.delete(agent);
      this.#settle(itemId, ms);
    } else if (ENDS.has(kind)) {
      this.#agents.delete(itemId);
      this.begun.delete(itemId);
      if (this.#lead === itemId) this.#lead = null;
      this.#settle(itemId, ms);
    }
  }

  #begin(itemId: string, moment: Moment): void {
    this.begun.add(itemId);
    if (!this.open.has(itemId)) this.open.set(itemId, moment);
  }

  /** Stops the item's time when nobody is at it any more. */
  #settle(itemId: string | null, ms: number): void {
    if (itemId === null || itemId === this.#lead || (this.#agents.get(itemId)?.size ?? 0) > 0) return;
    const from = this.open.get(itemId);
    if (from === undefined) return;
    this.done.push({ itemId, worked: [from.ms, ms] });
    this.open.delete(itemId);
  }
}

/** How a shift went. `until` says to when one nobody ended is counted. */
export const paceOf = (events: readonly NightEvent[], until: CountedTo | null = null): ShiftPace => {
  const moments = momentsOf(events);
  const clock = new ItemClock();
  for (const moment of moments) clock.see(moment);
  const work = workOf(moments);
  const first = work.at(0) ?? moments.at(0);
  const last = work.at(-1) ?? moments.at(-1);
  const on = last?.event.kind === TIMELINE_KINDS.clockOut ? null : until;
  const inHand = on === null ? [] : [...clock.open.values()].filter(({ ms }) => ms < on.items).map(({ ms }): Worked => [ms, on.items]);
  const worked = [...clock.done.map((stretch) => stretch.worked), ...inHand];
  const oneAfterAnother = worked.reduce((sum, [from, to]) => sum + (to - from) / SECOND_MS, 0);
  return {
    startAt: first?.event.at ?? null,
    endAt: last?.event.at ?? null,
    tookSeconds: first === undefined || last === undefined ? null : stretchesMs(work, Math.max(last.ms, on?.shift ?? last.ms)) / SECOND_MS,
    oneAfterAnotherSeconds: worked.length === 0 ? null : oneAfterAnother,
    peak: peakOf(worked),
    workingSince: new Map([...clock.open].map(([itemId, { event }]) => [itemId, event.at])),
    begun: clock.begun,
  };
};

/** The moments of one agent: its own, and the answers to what it parked. */
export const momentsOfAgent = (events: readonly NightEvent[], agent: Pick<ShiftSummary, "role" | "number" | "itemId">): readonly NightEvent[] => {
  const own = events.filter((event) => event.role === agent.role && event.number === agent.number && event.itemId === agent.itemId);
  const parked = new Set(own.flatMap((event) => (event.kind === TIMELINE_KINDS.decisionParked && event.decisionId !== null ? [event.decisionId] : [])));
  return events.filter((event) => own.includes(event) || (event.kind === TIMELINE_KINDS.decisionAnswered && event.decisionId !== null && parked.has(event.decisionId)));
};

/**
 * How one agent's own work went, from its own moments: each time it joined until it ended, or until `now`
 * while it works. Records that tell no moment of it leave its sessions' time.
 */
export const paceOfAgent = (own: readonly NightEvent[], agent: Pick<ShiftSummary, "state" | "gone" | "time">, now: number): ShiftPace => {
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
  return {
    startAt: moments[0]?.event.at ?? null,
    endAt: works && last !== undefined ? isoOf(until ?? last.ms) : (last?.event.at ?? null),
    tookSeconds: moments.length === 0 ? agent.time.workingSeconds : total / SECOND_MS,
    oneAfterAnotherSeconds: null,
    peak: 0,
    workingSince: new Map(),
    begun: new Set(),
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
  /** What it wrote. */
  readonly output: number;
}

/** The agents of one program and model that were noticed at work. */
interface HelperGroup {
  readonly key: string;
  readonly host: string;
  /** Null when no command named a model. */
  readonly name: string | null;
  readonly colour: string;
  readonly helpers: number;
  readonly seconds: number;
  /** Everything they read and wrote; null when any of them does not tell. */
  readonly tokens: number | null;
}

/** The noticed agents of a shift by program and model, each at work counted to `now`. */
export const helperGroups = (helpers: readonly TimelineHelper[], now: number): readonly HelperGroup[] => {
  const groups = new Map<string, HelperGroup>();
  for (const { host, model, from, to, tokens } of helpers) {
    const name = model === null ? null : modelNameOf(model);
    const key = `helpers-${host}/${name ?? ""}`;
    const seen = groups.get(key) ?? { key, host, name, colour: modelColourOf(model ?? host), helpers: 0, seconds: 0, tokens: 0 };
    const seconds = Math.max(0, (to ?? now / SECOND_MS) - from);
    groups.set(key, { ...seen, helpers: seen.helpers + 1, seconds: seen.seconds + seconds, tokens: seen.tokens === null || tokens === null ? null : seen.tokens + tokens });
  }
  return [...groups.values()];
};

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
