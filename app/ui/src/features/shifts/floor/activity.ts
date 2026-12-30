import { placeOf } from "@shared/agents/use-host-name";
import { AGENT_ROLES } from "@contracts/shifts";
import { type AllowanceReading, AVAILABILITY, RECORD_KINDS, REVIEW_STEPS, type TimelineEvent, TIMELINE_KINDS, type TimelineRecord, type TimelineResponse, type TimelineSeat } from "@contracts/timeline";
import { lettersOf } from "@shared/agents/host-look";
import { helpersIn, type NightEvent } from "../night";
import { agentOfMoment, COORDINATOR, workerId } from "./replay";
import type { CompetitionRecord, CompetitionStep } from "./scene/competition-state";
import type { EnergyDispenser, EnergyWindow } from "./scene/energy-state";
import type { ReviewStep } from "./scene/review-state";

const NO_RECORDS: readonly TimelineRecord[] = [];
/** What a timeline recorded besides its moments; one not read yet has nothing. */
export const recordsOf = (timeline: TimelineResponse | undefined): readonly TimelineRecord[] => timeline?.records ?? NO_RECORDS;

type RecordOf<K extends TimelineRecord["kind"]> = Extract<TimelineRecord, { readonly kind: K }>;

interface TimedReading extends AllowanceReading {
  readonly at: number;
  readonly agentId: string;
  /** The allowance it speaks of. One whose account is unknown is its agent's alone: nothing confirms that it is shared. */
  readonly source: string;
}
interface AgentMoment {
  readonly agentId: string;
  readonly at: number;
}
/** One of several in a row, since an agent may start and meet its limit within one second. */
interface OrderedMoment extends AgentMoment {
  readonly order: number;
}

/** Everything the scenes at the desks follow, over the whole shift and in time order. Each scene shows what had happened by its own clock. */
export interface FloorActivity {
  readonly reviews: ReadonlyMap<string, readonly ReviewStep[]>;
  readonly competitions: ReadonlyMap<string, CompetitionRecord>;
  readonly readings: readonly TimedReading[];
  /** When an agent was stopped by a limit, and when one set to work again. */
  readonly limits: readonly OrderedMoment[];
  readonly wakes: readonly OrderedMoment[];
  /** Subagents of the coordinator's own session, which draw on whatever it draws on. */
  readonly subagents: ReadonlySet<string>;
}

export const NO_ACTIVITY: FloorActivity = { reviews: new Map(), competitions: new Map(), readings: [], limits: [], wakes: [], subagents: new Set() };

const agentOf = (told: Pick<NightEvent, "role" | "number" | "itemId" | "helper">): string => (told.role === null && told.helper === undefined ? COORDINATOR : (agentOfMoment(told)?.id ?? COORDINATOR));

/** One item's review as its moments and records are read in order. */
class ReviewLog {
  readonly steps: ReviewStep[] = [];
  /** A Reviewer has had it. */
  #read = false;
  /** The round under way has a verdict, so the end of its session says nothing more. */
  #judged = false;
  /** Who already said that the work is done, since it took it up. */
  #made: string | null = null;

  moment(event: TimelineEvent, at: number): void {
    const by = agentOf(event);
    const [reviews, joined, ended] = [event.role === AGENT_ROLES.reviewer, event.kind === TIMELINE_KINDS.agentJoined, event.kind === TIMELINE_KINDS.agentEnded];
    const broke = event.failed || event.left !== null;
    this.#fromReviewer(reviews, joined, ended, broke, at, by);
    if (event.role !== AGENT_ROLES.builder || event.number !== null) return;
    if (joined) {
      this.#made = null;
      if (this.#read) this.add({ kind: REVIEW_STEPS.fixStarted, at, by });
    }
    if (ended && !broke && this.#made !== by) this.add({ kind: this.#read ? REVIEW_STEPS.fixed : REVIEW_STEPS.finished, at, by });
  }

  /** Records a Reviewer's join or end of a session. */
  #fromReviewer(reviews: boolean, joined: boolean, ended: boolean, broke: boolean, at: number, by: string): void {
    if (reviews && joined) this.add({ kind: this.#read ? REVIEW_STEPS.askedAgain : REVIEW_STEPS.asked, at, by });
    if (reviews && ended && !this.#judged) this.add({ kind: broke ? REVIEW_STEPS.cancelled : REVIEW_STEPS.ended, at });
  }

  add(step: ReviewStep): void {
    this.steps.push(step);
    if (step.kind === REVIEW_STEPS.asked || step.kind === REVIEW_STEPS.askedAgain) {
      this.#read = true;
      this.#judged = false;
    }
    if (step.kind === REVIEW_STEPS.approved || step.kind === REVIEW_STEPS.changesRequested) this.#judged = true;
    if (step.kind === REVIEW_STEPS.finished || step.kind === REVIEW_STEPS.fixed) this.#made = step.by;
  }
}

const reviewStepOf = (record: RecordOf<"review">, at: number): ReviewStep => {
  const { step } = record;
  switch (step) {
    case REVIEW_STEPS.finished:
    case REVIEW_STEPS.asked:
    case REVIEW_STEPS.fixStarted:
    case REVIEW_STEPS.fixed:
    case REVIEW_STEPS.askedAgain:
      return { kind: step, at, by: agentOf(record) };
    case REVIEW_STEPS.findings:
      return { kind: step, at, serious: record.serious === true };
    default:
      return { kind: step, at };
  }
};

type Mutable<T> = { -readonly [K in keyof T]: T[K] };
type OpenCompetition = Mutable<CompetitionRecord> & { candidates: { number: number; since: number }[]; judges: number[]; steps: CompetitionStep[] };

const opened = (known: OpenCompetition | undefined, { strategy, candidates, judges }: RecordOf<"competition">, since: number): OpenCompetition => {
  const competition = known ?? { strategy, candidates: [], judges: [], steps: [] };
  competition.strategy = strategy;
  for (const number of candidates) if (!competition.candidates.some((candidate) => candidate.number === number)) competition.candidates.push({ number, since });
  for (const judge of judges) if (!competition.judges.includes(judge)) competition.judges.push(judge);
  return competition;
};

const readingOf = (record: RecordOf<"allowance">, at: number): TimedReading => {
  const agentId = agentOf(record);
  const { reading } = record;
  return { ...reading, at, agentId, source: JSON.stringify([reading.host, reading.account ?? { of: agentId }]) };
};

/** Moments after which an agent works again. */
const WAKES: ReadonlySet<string> = new Set([TIMELINE_KINDS.start, TIMELINE_KINDS.itemStarted, TIMELINE_KINDS.agentJoined, TIMELINE_KINDS.revival]);

/**
 * What the scenes at the desks show, from the timeline's moments and whatever else is recorded. This is
 * the one place where a record becomes a step of a scene: another kind of record is another line here.
 *
 * The moments alone say when a Builder's session ended well, and when a Reviewer came and went. They do
 * not say what a review found, who voted for what, or what is left of an allowance: without records of
 * those, no finding, approval, vote or level is ever shown.
 */
export const activityOf = (events: readonly NightEvent[], records: readonly TimelineRecord[], seats: readonly Pick<TimelineSeat, "subagent" | "role" | "number" | "itemId">[] = []): FloorActivity => {
  const reviews = new Map<string, ReviewLog>();
  const competitions = new Map<string, OpenCompetition>();
  const readings: TimedReading[] = [];
  const limits: OrderedMoment[] = [];
  const wakes: OrderedMoment[] = [];
  const mark = (moments: OrderedMoment[], agentId: string, at: number): void => { moments.push({ agentId, at, order: limits.length + wakes.length }); };
  const reviewOf = (itemId: string): ReviewLog => {
    const log = reviews.get(itemId) ?? new ReviewLog();
    reviews.set(itemId, log);
    return log;
  };
  const see = (event: NightEvent, at: number): void => {
    const agentId = agentOf(event);
    if (event.kind === TIMELINE_KINDS.usageLimit) mark(limits, agentId, at);
    if (WAKES.has(event.kind)) mark(wakes, agentId, at);
    if (event.itemId !== null && event.role !== null) reviewOf(event.itemId).moment(event, at);
  };
  const note = (record: TimelineRecord, at: number): void => {
    if (record.kind === RECORD_KINDS.allowance) {
      const reading = readingOf(record, at);
      const before = readings.findLast(({ agentId }) => agentId === reading.agentId);
      readings.push(reading);
      if (reading.availability === AVAILABILITY.limited) mark(limits, reading.agentId, at);
      // It fell back to another allowance, so it goes on. A reading that names no account says nothing of that.
      else if (before !== undefined && (before.host !== reading.host || (before.account !== null && reading.account !== null && before.account !== reading.account))) mark(wakes, reading.agentId, at);
      return;
    }
    const { itemId } = record;
    if (itemId === null) return;
    if (record.kind === RECORD_KINDS.review) reviewOf(itemId).add(reviewStepOf(record, at));
    else if (record.kind === RECORD_KINDS.competition) competitions.set(itemId, opened(competitions.get(itemId), record, at));
    else competitions.get(itemId)?.steps.push({ ...record.step, at });
  };

  const seen = new Set<string>();
  const entries = [...events.map((event) => ({ at: Date.parse(event.at), id: event.id, tell: (at: number) => { see(event, at); } })), ...records.map((record) => ({ at: Date.parse(record.at), id: record.id, tell: (at: number) => { note(record, at); } }))];
  const ordered = entries.toSorted((left, right) => left.at - right.at);
  for (const { at, id, tell } of ordered) {
    if (Number.isNaN(at) || seen.has(id)) continue;
    seen.add(id);
    tell(at);
  }
  return {
    reviews: new Map([...reviews].filter(([, log]) => log.steps.length > 0).map(([itemId, log]) => [itemId, log.steps])),
    competitions,
    readings,
    limits,
    wakes,
    subagents: new Set(seats.flatMap(({ subagent, role, number, itemId }) => (subagent && role !== null ? [workerId(role, number, itemId)] : [])).concat(helpersIn(events).flatMap((helper) => (helper.subagent ? [agentOf({ role: null, number: null, itemId: helper.itemId, helper })] : [])))),
  };
};

/** The words of the allowances, in the reader's language. */
export interface AllowanceNames {
  /** The allowance of a place, `host` or `host/connection`, with its number among several of that place; null for the only one. */
  readonly allowance: (place: string, number: number | null) => string;
  readonly window: (limit: string, window: string) => string;
}

/** An agent's draw on an allowance. */
export interface Draw {
  readonly dispenserId: string;
  /** Since when it waits at a limit; null while it does not. */
  readonly waitsSince: number | null;
}

/** The allowances as they stood at one instant, and until when nothing about them changes. */
export interface EnergyMoment {
  readonly dispensers: readonly EnergyDispenser[];
  readonly draws: ReadonlyMap<string, Draw>;
  readonly from: number;
  readonly until: number;
}

const UNSPECIFIED = "unspecified";

/** Readings by what `keyOf` says of each, every group and every reading in the order given. */
const gathered = (readings: readonly TimedReading[], keyOf: (reading: TimedReading) => string): ReadonlyMap<string, readonly TimedReading[]> => {
  const groups = new Map<string, TimedReading[]>();
  for (const reading of readings) {
    const key = keyOf(reading);
    const group = groups.get(key);
    if (group === undefined) groups.set(key, [reading]);
    else group.push(reading);
  }
  return groups;
};
/**
 * The readings with whose allowance each speaks of, as far as they say. One that names no account, such
 * as a limit read from what an agent printed, speaks of the account that agent is known to draw on there.
 */
const settled = (readings: readonly TimedReading[]): readonly TimedReading[] => {
  const keyOf = ({ agentId, host }: TimedReading): string => JSON.stringify([agentId, host]);
  const known = new Map(readings.filter(({ account }) => account !== null).map((reading) => [keyOf(reading), reading.source]));
  return readings.map((reading) => (reading.account === null ? { ...reading, source: known.get(keyOf(reading)) ?? reading.source } : reading));
};
const windowKeyOf = ({ limit, window }: TimedReading): string => JSON.stringify([limit, window]);

/** One window of an allowance after each of its readings, oldest first. */
const windowOf = (readings: readonly TimedReading[], at: number, names: AllowanceNames): EnergyWindow | null => {
  const last = readings.at(-1);
  if (last === undefined) return null;
  const changed = readings.findLast((reading) => reading.availability !== last.availability);
  const since = changed === undefined ? readings[0] : readings[readings.indexOf(changed) + 1];
  const resetsAt = last.resetsAt === null ? null : Date.parse(last.resetsAt);
  // What was left before a reset says nothing of what is left after it.
  const stale = resetsAt !== null && at >= resetsAt;
  return {
    id: windowKeyOf(last),
    // A host that calls its general limit by its own name says nothing more than the dispenser does.
    label: names.window(last.limit === last.host ? "" : last.limit, last.window ?? UNSPECIFIED),
    remaining: last.remainingPercent,
    previous: readings.findLast((reading) => reading !== last && reading.remainingPercent !== null)?.remainingPercent ?? null,
    measuredAt: last.at,
    resetsAt,
    availability: stale ? AVAILABILITY.unknown : last.availability,
    availableSince: since?.at ?? last.at,
    stale,
  };
};

const NAMED_WINDOWS: Partial<Readonly<Record<string, number>>> = { "five-hour": 300, weekly: 10_080, monthly: 43_200 };
/** The minutes of a window that has no name of its own; null for one that has. */
export const minutesOf = (window: string): number | null => {
  const minutes = /^(\d+)-minutes$/.exec(window)?.[1];
  return minutes === undefined ? null : Number(minutes);
};
/** How many minutes a window lasts, so that an allowance shows them in one order whichever was read first. */
const lastsOf = ({ window }: TimedReading): number => minutesOf(window ?? "") ?? NAMED_WINDOWS[window ?? ""] ?? Number.MAX_SAFE_INTEGER;

const windowsOf = (readings: readonly TimedReading[], at: number, names: AllowanceNames): readonly EnergyWindow[] => {
  const told = readings.filter(({ window }) => window !== null);
  const byWindow = gathered(told, windowKeyOf);
  const windows = [...byWindow.values()].sort(([left], [right]) => (left === undefined || right === undefined ? 0 : lastsOf(left) - lastsOf(right))).flatMap((own) => {
    const last = own.at(-1);
    // A refusal that named no window gives way to a newer word that the account is served.
    if (last?.window === UNSPECIFIED && told.some((other) => other.at > last.at && other.availability === AVAILABILITY.available)) return [];
    return windowOf(own, at, names) ?? [];
  });
  if (windows.length > 0) return windows;
  const first = readings[0]?.at ?? at;
  return [{ id: UNSPECIFIED, label: names.window("", UNSPECIFIED), remaining: null, previous: null, measuredAt: first, resetsAt: null, availability: AVAILABILITY.unknown, availableSince: first, stale: false }];
};

/** Since when an agent waits at a limit: the first that stopped it since it last set to work. */
const waitOf = ({ limits, wakes }: FloorActivity, agentId: string, at: number): number | null => {
  const woke = wakes.findLast((wake) => wake.agentId === agentId && wake.at <= at)?.order ?? -1;
  return limits.find((limit) => limit.agentId === agentId && limit.order > woke && limit.at <= at)?.at ?? null;
};

/** The allowances at `at`, from the readings made by then. They stand in the order they were first read. */
export const energyAt = (activity: FloorActivity, at: number, names: AllowanceNames): EnergyMoment => {
  const past = settled(activity.readings.filter((reading) => reading.at <= at));
  const sources = [...gathered(past, ({ source }) => source)];
  const counts = new Map<string, number>();
  const placeIn = (readings: readonly TimedReading[]): string => (readings[0] === undefined ? "" : placeOf(readings[0]));
  const several = new Set(sources.map(([, readings]) => placeIn(readings)).filter((place, index, places) => places.indexOf(place) !== index));
  const dispensers = sources.map(([id, readings]): EnergyDispenser => {
    const host = readings[0]?.host ?? "";
    const place = placeIn(readings);
    const count = (counts.get(place) ?? 0) + 1;
    counts.set(place, count);
    const number = several.has(place) ? count : null;
    return { id, provider: host, label: names.allowance(place, number), mark: `${lettersOf(host)}${number === null ? "" : String(number)}`, windows: windowsOf(readings, at, names) };
  });
  const draws = new Map<string, Draw>();
  for (const { agentId, source } of past) draws.set(agentId, { dispenserId: source, waitsSince: waitOf(activity, agentId, at) });
  const coordinators = draws.get(COORDINATOR);
  if (coordinators !== undefined) for (const agentId of activity.subagents) if (!draws.has(agentId)) draws.set(agentId, coordinators);
  const changes = [
    ...[activity.readings, activity.limits, activity.wakes].flatMap((moments: readonly AgentMoment[]) => moments.find((moment) => moment.at > at)?.at ?? []),
    ...dispensers.flatMap(({ windows }) => windows.flatMap(({ resetsAt }) => (resetsAt !== null && resetsAt > at ? [resetsAt] : []))),
  ];
  return { dispensers, draws, from: at, until: Math.min(Infinity, ...changes) };
};

/** How many windows each allowance of the shift ever has, so the room has space for all of them from the start. */
export const allowanceSizes = ({ readings }: FloorActivity): readonly number[] =>
  [...gathered(settled(readings), ({ source }) => source).values()].map((own) => Math.max(1, new Set(own.filter(({ window }) => window !== null).map(windowKeyOf)).size));
