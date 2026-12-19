import { RUN_ROLES } from "@contracts/runs";
import { type TimelineEvent, TIMELINE_KINDS, type TimelineResponse } from "@contracts/timeline";
import { COORDINATOR, workerId } from "./replay";
import type { CompetitionRecord, CompetitionStep, Strategy } from "./scene/competition-state";
import { AVAILABILITY, type Availability, type EnergyDispenser, type EnergyWindow } from "./scene/energy-state";
import { REVIEW_STEPS, type ReviewStep } from "./scene/review-state";

/** When something was recorded, at which item, and by whom: an agent by its role, lane and item; the coordinator with no role. */
type Stamp = Pick<TimelineEvent, "id" | "at" | "itemId" | "role" | "lane">;
type Untimed<S> = S extends CompetitionStep ? Omit<S, "at"> : never;

/** What a host said of an allowance, or that an agent draws on it. The account is a digest; null when the host does not name one. */
export interface AllowanceReading {
  readonly host: string;
  readonly account: string | null;
  /** Which of the account's independent limits it is; empty for the general one. */
  readonly limit: string;
  /** `five-hour`, `weekly`, `monthly`, `<n>-minutes` or `unspecified`; null when only the agent's draw was recorded. */
  readonly window: string | null;
  readonly remainingPercent: number | null;
  readonly resetsAt: string | null;
  readonly availability: Availability;
}

/** What a shift's records say of its reviews, its competitions and its allowances, besides its timeline's moments. */
export type ActivityRecord = Stamp &
  (
    | { readonly kind: "review"; readonly step: ReviewStep["kind"]; /** For findings: whether any is serious. */ readonly serious?: boolean }
    /** A competition opened, or gained candidates or Judges. */
    | { readonly kind: "competition"; readonly strategy: Strategy; readonly candidates: readonly number[]; readonly judges: readonly number[] }
    | { readonly kind: "competition-step"; readonly step: Untimed<CompetitionStep> }
    | { readonly kind: "allowance"; readonly reading: AllowanceReading }
  );

const NO_RECORDS: readonly ActivityRecord[] = [];
/** The records that came with a timeline; one that brings none has none. */
export const recordsOf = (timeline: TimelineResponse & { readonly records?: readonly ActivityRecord[] } | undefined): readonly ActivityRecord[] => timeline?.records ?? NO_RECORDS;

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

/** Everything the scenes at the desks follow, over the whole shift and in time order. Each scene shows what had happened by its own clock. */
export interface FloorActivity {
  readonly reviews: ReadonlyMap<string, readonly ReviewStep[]>;
  readonly competitions: ReadonlyMap<string, CompetitionRecord>;
  readonly readings: readonly TimedReading[];
  /** When an agent was stopped by a limit, and when one set to work again. */
  readonly limits: readonly AgentMoment[];
  readonly wakes: readonly AgentMoment[];
}

export const NO_ACTIVITY: FloorActivity = { reviews: new Map(), competitions: new Map(), readings: [], limits: [], wakes: [] };

const agentOf = ({ role, lane, itemId }: Stamp): string => (role === null || itemId === null ? COORDINATOR : workerId(role, lane, itemId));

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
    const [reviews, joined, ended] = [event.role === RUN_ROLES.review, event.kind === TIMELINE_KINDS.helperJoined, event.kind === TIMELINE_KINDS.helperEnded];
    const broke = event.failed || event.left !== null;
    if (reviews && joined) this.add({ kind: this.#read ? REVIEW_STEPS.askedAgain : REVIEW_STEPS.asked, at, by });
    if (reviews && ended && !this.#judged) this.add({ kind: broke ? REVIEW_STEPS.cancelled : REVIEW_STEPS.ended, at });
    if (event.role !== RUN_ROLES.helper) return;
    if (joined) {
      this.#made = null;
      if (this.#read) this.add({ kind: REVIEW_STEPS.fixStarted, at, by });
    }
    if (ended && !broke && this.#made !== by) this.add({ kind: this.#read ? REVIEW_STEPS.fixed : REVIEW_STEPS.finished, at, by });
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

const reviewStepOf = (record: Extract<ActivityRecord, { readonly kind: "review" }>, at: number): ReviewStep => {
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

const opened = (known: OpenCompetition | undefined, { strategy, candidates, judges }: Extract<ActivityRecord, { readonly kind: "competition" }>, since: number): OpenCompetition => {
  const competition = known ?? { strategy, candidates: [], judges: [], steps: [] };
  competition.strategy = strategy;
  for (const number of candidates) if (!competition.candidates.some((candidate) => candidate.number === number)) competition.candidates.push({ number, since });
  for (const judge of judges) if (!competition.judges.includes(judge)) competition.judges.push(judge);
  return competition;
};

const readingOf = (record: Extract<ActivityRecord, { readonly kind: "allowance" }>, at: number): TimedReading => {
  const agentId = agentOf(record);
  const { reading } = record;
  return { ...reading, at, agentId, source: JSON.stringify([reading.host, reading.account ?? { of: agentId }]) };
};

/** Moments after which an agent works again. */
const WAKES: ReadonlySet<string> = new Set([TIMELINE_KINDS.start, TIMELINE_KINDS.itemStarted, TIMELINE_KINDS.helperJoined, TIMELINE_KINDS.revival]);

/**
 * What the scenes at the desks show, from the timeline's moments and whatever else is recorded. This is
 * the one place where a record becomes a step of a scene: another kind of record is another line here.
 *
 * The moments alone say when a Builder's session ended well, and when a Reviewer came and went. They do
 * not say what a review found, who voted for what, or what is left of an allowance: without records of
 * those, no finding, approval, vote or level is ever shown.
 */
export const activityOf = (events: readonly TimelineEvent[], records: readonly ActivityRecord[]): FloorActivity => {
  const reviews = new Map<string, ReviewLog>();
  const competitions = new Map<string, OpenCompetition>();
  const readings: TimedReading[] = [];
  const limits: AgentMoment[] = [];
  const wakes: AgentMoment[] = [];
  const reviewOf = (itemId: string): ReviewLog => {
    const log = reviews.get(itemId) ?? new ReviewLog();
    reviews.set(itemId, log);
    return log;
  };
  const see = (event: TimelineEvent, at: number): void => {
    const agentId = agentOf(event);
    if (event.kind === TIMELINE_KINDS.usageLimit) limits.push({ agentId, at });
    if (WAKES.has(event.kind)) wakes.push({ agentId, at });
    if (event.itemId !== null && event.role !== null) reviewOf(event.itemId).moment(event, at);
  };
  const note = (record: ActivityRecord, at: number): void => {
    if (record.kind === "allowance") {
      const reading = readingOf(record, at);
      const before = readings.findLast(({ agentId }) => agentId === reading.agentId);
      readings.push(reading);
      if (reading.availability === AVAILABILITY.limited) limits.push({ agentId: reading.agentId, at });
      // It fell back to another allowance, so it goes on.
      else if (before !== undefined && before.source !== reading.source) wakes.push({ agentId: reading.agentId, at });
      return;
    }
    const { itemId } = record;
    if (itemId === null) return;
    if (record.kind === "review") reviewOf(itemId).add(reviewStepOf(record, at));
    else if (record.kind === "competition") competitions.set(itemId, opened(competitions.get(itemId), record, at));
    else competitions.get(itemId)?.steps.push({ ...record.step, at });
  };

  const seen = new Set<string>();
  const entries = [...events.map((event) => ({ at: Date.parse(event.at), id: event.id, tell: (at: number) => { see(event, at); } })), ...records.map((record) => ({ at: Date.parse(record.at), id: record.id, tell: (at: number) => { note(record, at); } }))];
  for (const { at, id, tell } of entries.sort((left, right) => left.at - right.at)) {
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
  };
};

/** The words of the allowances, in the reader's language. */
export interface AllowanceNames {
  /** A host's allowance, with its number among several of that host; null for the only one. */
  readonly allowance: (host: string, number: number | null) => string;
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
    label: names.window(last.limit, last.window ?? UNSPECIFIED),
    remaining: last.remainingPercent,
    previous: readings.findLast((reading) => reading !== last && reading.remainingPercent !== null)?.remainingPercent ?? null,
    measuredAt: last.at,
    resetsAt,
    availability: stale ? AVAILABILITY.unknown : last.availability,
    availableSince: since?.at ?? last.at,
    stale,
  };
};

const windowsOf = (readings: readonly TimedReading[], at: number, names: AllowanceNames): readonly EnergyWindow[] => {
  const told = readings.filter(({ window }) => window !== null);
  const byWindow = gathered(told, windowKeyOf);
  const windows = [...byWindow.values()].flatMap((own) => {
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
  const woke = wakes.findLast((wake) => wake.agentId === agentId && wake.at <= at)?.at ?? -Infinity;
  return limits.find((limit) => limit.agentId === agentId && limit.at > woke && limit.at <= at)?.at ?? null;
};

/** The allowances at `at`, from the readings made by then. They stand in the order they were first read. */
export const energyAt = (activity: FloorActivity, at: number, names: AllowanceNames): EnergyMoment => {
  const past = activity.readings.filter((reading) => reading.at <= at);
  const sources = [...gathered(past, ({ source }) => source)];
  const counts = new Map<string, number>();
  const several = new Set(sources.map(([, readings]) => readings[0]?.host ?? "").filter((host, index, hosts) => hosts.indexOf(host) !== index));
  const dispensers = sources.map(([id, readings]): EnergyDispenser => {
    const host = readings[0]?.host ?? "";
    const count = (counts.get(host) ?? 0) + 1;
    counts.set(host, count);
    const number = several.has(host) ? count : null;
    return { id, provider: host, label: names.allowance(host, number), mark: `${host.slice(0, 1).toUpperCase()}${host.slice(1, 2)}${number === null ? "" : String(number)}`, windows: windowsOf(readings, at, names) };
  });
  const draws = new Map<string, Draw>();
  for (const { agentId, source } of past) draws.set(agentId, { dispenserId: source, waitsSince: waitOf(activity, agentId, at) });
  const changes = [
    ...[activity.readings, activity.limits, activity.wakes].flatMap((moments: readonly AgentMoment[]) => moments.find((moment) => moment.at > at)?.at ?? []),
    ...dispensers.flatMap(({ windows }) => windows.flatMap(({ resetsAt }) => (resetsAt !== null && resetsAt > at ? [resetsAt] : []))),
  ];
  return { dispensers, draws, from: at, until: Math.min(Infinity, ...changes) };
};

/** How many windows each allowance of the shift ever has, so the room has space for all of them from the start. */
export const allowanceSizes = ({ readings }: FloorActivity): readonly number[] =>
  [...gathered(readings, ({ source }) => source).values()].map((own) => Math.max(1, new Set(own.filter(({ window }) => window !== null).map(windowKeyOf)).size));
