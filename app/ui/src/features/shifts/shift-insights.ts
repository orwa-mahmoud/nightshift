import { placeOf } from "@shared/agents/use-host-name";
import type { AgentRole, ModelWork, ShiftDetail, ShiftModel, ShiftPause, ShiftSummary, TokenCount } from "@contracts/shifts";
import { MODEL_RUNS, SHIFT_STATES } from "@contracts/shifts";
import { tokensOf } from "./receipt-tokens";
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
  /** How long it took without its pauses, up to now while it runs; null when its records do not say. */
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

/** What a talk leaves on the record whether the shift is on or off. */
const QUESTIONS: ReadonlySet<NightEvent["kind"]> = new Set([TIMELINE_KINDS.decisionParked, TIMELINE_KINDS.decisionAnswered]);

/**
 * The shift's own moments. A person's answer may come days later, and a question may be parked while the plan
 * is written or in a talk after the clock-out: none of them is the shift at work. A shift whose only moments are
 * questions keeps them.
 */
const workOf = (moments: readonly Moment[]): readonly Moment[] => {
  const own = moments.filter((moment) => moment.event.kind !== TIMELINE_KINDS.decisionAnswered);
  let isOn = false;
  const work = own.filter(({ event: { kind } }) => {
    if (QUESTIONS.has(kind)) return isOn;
    isOn = kind !== TIMELINE_KINDS.clockOut;
    return true;
  });
  return work.length === 0 ? own : work;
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

/** What of a shift says how long it took. */
type Timed = Pick<ShiftSummary, "state" | "gone" | "idleSince" | "startedAt" | "lastActiveAt" | "stoodStillSeconds">;

/**
 * How long a shift took: from its start to its last work, or to where one nobody ended is counted, without its
 * pauses. Every screen that says a shift's time says this one. Null for a shift that never started, and for one
 * whose records do not say how long a pause lasted.
 */
export const tookOf = (shift: Timed, now: number): number | null => {
  const { startedAt, lastActiveAt, stoodStillSeconds = 0 } = shift;
  if (startedAt === undefined || stoodStillSeconds === null) return null;
  const until = countedTo(shift, now)?.shift ?? (lastActiveAt === undefined ? null : Date.parse(lastActiveAt));
  return until === null ? null : Math.max(0, (until - Date.parse(startedAt)) / SECOND_MS - stoodStillSeconds);
};

/** A stretch in which an item was worked, in milliseconds. */
type Worked = readonly [from: number, to: number];

/** The pauses of a shift as stretches; one that has not ended has no end. */
const stretchesOf = (pauses: readonly ShiftPause[]): readonly Worked[] => pauses.map(({ from, to }): Worked => [Date.parse(from), to === null ? Number.POSITIVE_INFINITY : Date.parse(to)]);

/** The parts of a stretch that lie in none of the `pauses`. */
const outside = (stretch: Worked, pauses: readonly Worked[]): readonly Worked[] =>
  pauses.reduce<readonly Worked[]>((parts, [paused, wentOn]) => parts.flatMap(([from, to]): Worked[] => [[from, Math.min(to, paused)], [Math.max(from, wentOn), to]]).filter(([from, to]) => from < to), [stretch]);

/**
 * When each item was worked, from its moments in order: while an agent is at it, and while it is the one
 * the Coordinator took up last. Once neither holds its time stops, done or not, so two items are worked at
 * one time only where the records name somebody at each of them. No item is worked between a clock-out and
 * the shift's next moment.
 */
class ItemClock {
  readonly done: { readonly itemId: string; readonly worked: Worked }[] = [];
  readonly open = new Map<string, Moment>();
  readonly begun = new Set<string>();
  readonly #agents = new Map<string, Set<string>>();
  #lead: string | null = null;
  #stopped: number | null = null;

  see(moment: Moment): void {
    const { event, ms } = moment;
    if (event.kind === TIMELINE_KINDS.clockOut) this.#stopped ??= ms;
    else if (!QUESTIONS.has(event.kind)) this.#goOn(moment);
    const { itemId, kind } = event;
    if (itemId === null) return;
    const agent = agentOfMoment(event)?.id ?? "";
    if (kind === TIMELINE_KINDS.itemStarted) {
      const before = this.#lead;
      this.#lead = itemId;
      this.#begin(itemId, moment);
      if (before !== null) this.#settle(before, ms);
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

  /** Takes the time the shift was off out of the items it had in hand. */
  #goOn(moment: Moment): void {
    const stopped = this.#stopped;
    this.#stopped = null;
    if (stopped === null) return;
    for (const [itemId, { ms }] of this.open) {
      if (ms < stopped) this.done.push({ itemId, worked: [ms, stopped] });
      this.open.set(itemId, moment);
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

/** What a shift's records say of its time beside its moments. */
type Told = Timed & Pick<ShiftDetail, "history">;

/** How a shift went, from its moments and what its records say of its time; null for a shift not read yet. `now` is to when one nobody ended is counted. */
export const paceOf = (events: readonly NightEvent[], shift: Told | null, now: number): ShiftPace => {
  const moments = momentsOf(events);
  const clock = new ItemClock();
  for (const moment of moments) clock.see(moment);
  const work = workOf(moments);
  const first = work.at(0) ?? moments.at(0);
  const last = work.at(-1) ?? moments.at(-1);
  const on = shift === null || last?.event.kind === TIMELINE_KINDS.clockOut ? null : countedTo(shift, now);
  const inHand = on === null ? [] : [...clock.open.values()].filter(({ ms }) => ms < on.items).map(({ ms }): Worked => [ms, on.items]);
  const pauses = stretchesOf(shift?.history?.pauses ?? []);
  const worked = [...clock.done.map((stretch) => stretch.worked), ...inHand].flatMap((stretch) => outside(stretch, pauses));
  const oneAfterAnother = worked.reduce((sum, [from, to]) => sum + (to - from) / SECOND_MS, 0);
  return {
    startAt: shift?.startedAt ?? first?.event.at ?? null,
    endAt: shift?.lastActiveAt ?? last?.event.at ?? null,
    tookSeconds: shift === null ? null : tookOf(shift, now),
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

const NO_TOKENS: TokenCount = { input: 0, cacheWrite: 0, cacheRead: 0, output: 0, reasoning: 0 };

const modelKey = (model: ShiftModel): string => `${placeOf(model)}/${model.model}`;

/**
 * What the Coordinator of a shift ran on, for where no stretch of its work is on record: its model
 * when the shift names one alone, and only its agent when it changed model. Undefined when nothing tells.
 */
export const ownModelOf = ({ models }: Pick<ShiftSummary, "models">): ShiftModel | undefined => {
  const [first] = models;
  if (first === undefined || models.length === 1) return first;
  return models.every(({ host }) => host === first.host) ? { host: first.host, connection: null, model: "" } : undefined;
};

const addTokens = (left: TokenCount, right: TokenCount): TokenCount => ({
  input: left.input + right.input,
  cacheWrite: left.cacheWrite + right.cacheWrite,
  cacheRead: left.cacheRead + right.cacheRead,
  output: left.output + right.output,
  reasoning: left.reasoning + right.reasoning,
});

/** What each model of a run did. A core that does not send it told the run's own time and tokens alone, which its first model then has. */
const workIn = (run: ShiftSummary, agents: readonly ShiftSummary[]): readonly ModelWork[] => {
  if (run.work !== undefined) return run.work;
  const [first] = run.models;
  const seconds = agents.reduce((left, agent) => left - agent.time.workingSeconds, run.time.workingSeconds);
  if (first === undefined && seconds <= 0) return [];
  return [{ ran: MODEL_RUNS.own, host: first?.host ?? "", connection: first?.connection ?? null, model: first?.model ?? null, agents: 1, seconds: Math.max(0, seconds), tokens: run.tokens, unsplitTokens: 0, untold: 0, untimed: 0 }];
};

/** In which way a model worked on a shift: as one of its roles, as subagents, or as agents noticed beside it. */
export type WorkedAs = AgentRole | typeof MODEL_RUNS.subagent | typeof MODEL_RUNS.helper;

/** What one model of one host did on a shift, whoever ran it. */
export interface ModelTotal {
  readonly key: string;
  /** Null when the records never named the model. */
  readonly name: string | null;
  readonly colour: string;
  /** Its host, and the connection it was on. */
  readonly place: string;
  /** Who ran it, and how many of each. */
  readonly as: readonly { readonly role: WorkedAs; readonly count: number }[];
  readonly seconds: number;
  readonly tokens: TokenCount;
  /** Tokens nobody told the kinds of. */
  readonly unsplit: number;
  /** How many of its agents told no tokens. */
  readonly untold: number;
  /** How many of its agents have no time on record. */
  readonly untimed: number;
}

/** Every token a model used. */
export const allTokens = ({ tokens, unsplit }: Pick<ModelTotal, "tokens" | "unsplit">): number => (tokensOf(tokens) ?? 0) + unsplit;

/** What each model did on a shift, its agents' work and that of the agents noticed beside it included: the one that used the most tokens first. */
export const modelTotals = (shift: ShiftDetail): readonly ModelTotal[] => {
  const totals = new Map<string, ModelTotal>();
  const count = (role: AgentRole, work: ModelWork): void => {
    const name = work.model === null ? null : modelNameOf(work.model);
    const place = placeOf(work);
    const key = `${place}/${name ?? ""}`;
    const as: WorkedAs = work.ran === MODEL_RUNS.own ? role : work.ran;
    const seen = totals.get(key) ?? { key, name, colour: modelColourOf(work.model ?? work.host), place, as: [], seconds: 0, tokens: NO_TOKENS, unsplit: 0, untold: 0, untimed: 0 };
    const known = seen.as.some((who) => who.role === as);
    totals.set(key, {
      ...seen,
      as: known ? seen.as.map((who) => (who.role === as ? { ...who, count: who.count + work.agents } : who)) : [...seen.as, { role: as, count: work.agents }],
      seconds: seen.seconds + work.seconds,
      tokens: addTokens(seen.tokens, work.tokens),
      unsplit: seen.unsplit + work.unsplitTokens,
      untold: seen.untold + work.untold,
      untimed: seen.untimed + work.untimed,
    });
  };
  for (const run of [shift, ...shift.agents]) for (const work of workIn(run, run === shift ? shift.agents : [])) count(run.role, work);
  return [...totals.values()].sort((left, right) => allTokens(right) - allTokens(left));
};

/** What every model of a shift did together: the exact sums of what each of them shows. */
export const sumOfModels = (models: readonly ModelTotal[]): Pick<ModelTotal, "tokens" | "unsplit" | "untold" | "untimed"> =>
  models.reduce(
    (sum, model) => ({ tokens: addTokens(sum.tokens, model.tokens), unsplit: sum.unsplit + model.unsplit, untold: sum.untold + model.untold, untimed: sum.untimed + model.untimed }),
    { tokens: NO_TOKENS, unsplit: 0, untold: 0, untimed: 0 },
  );

/** A shift as a whole: what its agents did beside its own work, and its time, tokens and models with theirs. */
export const withAgents = (shift: ShiftSummary, all: readonly ShiftSummary[]): ShiftSummary => {
  const agents = all.filter((each) => each.parentId === shift.id);
  const work = [...workIn(shift, agents), ...agents.flatMap((agent) => workIn(agent, []))];
  const ran = work.flatMap(({ host, connection, model }) => (model === null ? [] : [{ host, connection, model }]));
  const models = new Map([...ran, ...[shift, ...agents].flatMap((run) => run.models)].map((model) => [modelKey(model), model]));
  return {
    ...shift,
    work,
    time: { ...shift.time, workingSeconds: work.reduce((sum, { seconds }) => sum + seconds, 0) },
    tokens: work.reduce((sum, { tokens }) => addTokens(sum, tokens), NO_TOKENS),
    models: [...models.values()],
  };
};

/** Orders shifts by name, the newest first: the tenth shift of a day comes before its second. */
export const newestNameFirst = (left: string, right: string): number => right.localeCompare(left, undefined, { numeric: true });

/** The shifts that are not filed, as a person looks for them: by how they stand, then the newest name first. */
export const byStanding = (shifts: readonly ShiftSummary[]): ShiftSummary[] =>
  [...shifts].sort((left, right) => placeInList(left) - placeInList(right) || newestNameFirst(left.id, right.id));
