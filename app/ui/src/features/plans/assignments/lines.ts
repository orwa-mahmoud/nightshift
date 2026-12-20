import type { Assignment, AssignmentOrigin, Plan, PlanAgent, PlanItem, ReviewAssignment } from "@contracts/plans";
import { ASSIGNMENT_ORIGINS, PLAN_PLACES, REVIEW_CHOICES } from "@contracts/plans";
import { STRATEGIES } from "@contracts/timeline";
import { PLAN_ACTIONS } from "../action-keys";
import { namedIn } from "./said";

/**
 * One line of a plan, or one entry of a line, that says something about an agent. An item's place
 * is its number, null for the plan's line for every item; entries count from 1.
 */
export type LineRef =
  | { readonly place: typeof PLAN_PLACES.coordinator }
  | { readonly place: typeof PLAN_PLACES.anyBuilder; readonly entry: number }
  | { readonly place: typeof PLAN_PLACES.builder | typeof PLAN_PLACES.reviewer; readonly item: number | null }
  | { readonly place: typeof PLAN_PLACES.fallback; readonly item: number | null; readonly entry: number }
  | { readonly place: typeof PLAN_PLACES.candidate | typeof PLAN_PLACES.judge; readonly item: number; readonly entry: number };

const itemOf = (plan: Plan, number: number | null): PlanItem | undefined => plan.items.find((item) => item.number === number);

/** Who builds, reviews and takes over by the lines of one item, or of the plan for every item. */
const rolesAt = (plan: Plan, item: number | null) => (item === null ? plan.roles : itemOf(plan, item));

/** A review line's agent; null when nobody reviews. */
export const reviewerSaid = (review: ReviewAssignment | null | undefined): Assignment | null => (review === undefined || review === null || review === REVIEW_CHOICES.none ? null : review);

/** What a line says now; null when it says nothing. */
export const saidAt = (plan: Plan, ref: LineRef): ReviewAssignment | null => {
  switch (ref.place) {
    case PLAN_PLACES.coordinator:
      return plan.team.coordinator;
    case PLAN_PLACES.anyBuilder:
      return plan.team.builders?.seats[ref.entry - 1]?.seat ?? null;
    case PLAN_PLACES.builder:
      return rolesAt(plan, ref.item)?.builder ?? null;
    case PLAN_PLACES.reviewer:
      return rolesAt(plan, ref.item)?.review ?? null;
    case PLAN_PLACES.fallback:
      return rolesAt(plan, ref.item)?.fallback[ref.entry - 1] ?? null;
    case PLAN_PLACES.candidate:
      return itemOf(plan, ref.item)?.competition?.candidates[ref.entry - 1] ?? null;
    case PLAN_PLACES.judge:
      return itemOf(plan, ref.item)?.competition?.judge.agents[ref.entry - 1] ?? null;
  }
};

/** The lines a place falls back on, the nearest first, as the core reads them. */
export const widerThan = (plan: Plan, ref: LineRef): readonly (Assignment | null)[] => {
  switch (ref.place) {
    case PLAN_PLACES.builder:
      return ref.item === null ? [] : [plan.roles.builder];
    case PLAN_PLACES.reviewer:
      return ref.item === null ? [] : [reviewerSaid(plan.roles.review)];
    case PLAN_PLACES.candidate:
    case PLAN_PLACES.fallback:
      return ref.item === null ? [plan.roles.builder] : [itemOf(plan, ref.item)?.builder ?? null, plan.roles.builder];
    default:
      return [];
  }
};

/** The entries with the one at `entry` set, or taken out for null; one past the last is added. */
const withEntry = <T,>(all: readonly T[], entry: number, next: T | null): readonly T[] => (next === null ? all.filter((_, at) => at !== entry - 1) : entry > all.length ? [...all, next] : all.map((each, at) => (at === entry - 1 ? next : each)));

interface Change {
  readonly action: string;
  readonly args: Readonly<Record<string, unknown>>;
}

const onRoles = (plan: Plan, item: number | null, lines: Readonly<Record<string, unknown>>): Change =>
  item === null ? { action: PLAN_ACTIONS.roles, args: lines } : { action: PLAN_ACTIONS.assign, args: { item: itemOf(plan, item)?.id ?? item, ...lines } };

/** The action that has a line say `next`, null for nothing: the line goes, or the entry leaves its list. */
export const changeAt = (plan: Plan, ref: LineRef, next: ReviewAssignment | null): Change => {
  const agent = reviewerSaid(next);
  switch (ref.place) {
    case PLAN_PLACES.coordinator:
      return { action: PLAN_ACTIONS.team, args: { coordinator: agent } };
    case PLAN_PLACES.anyBuilder: {
      const { atOnce, seats } = plan.team.builders ?? { atOnce: 1, seats: [] };
      const entries = agent === null ? withEntry(seats, ref.entry, null) : withEntry(seats, ref.entry, { count: seats[ref.entry - 1]?.count ?? 1, seat: agent });
      return { action: PLAN_ACTIONS.team, args: { builders: { atOnce: entries.length === seats.length || entries.length === 0 ? atOnce : entries.reduce((sum, { count }) => sum + count, 0), seats: entries } } };
    }
    case PLAN_PLACES.builder:
      return onRoles(plan, ref.item, { builder: agent });
    case PLAN_PLACES.reviewer:
      return onRoles(plan, ref.item, { review: next });
    case PLAN_PLACES.fallback:
      return onRoles(plan, ref.item, { fallback: withEntry(rolesAt(plan, ref.item)?.fallback ?? [], ref.entry, agent) });
    case PLAN_PLACES.candidate: {
      const now = itemOf(plan, ref.item)?.competition?.candidates ?? [];
      return { action: PLAN_ACTIONS.compete, args: { item: itemOf(plan, ref.item)?.id ?? ref.item, candidates: now.map((each, at) => (at === ref.entry - 1 ? agent : each)) } };
    }
    case PLAN_PLACES.judge:
      return { action: PLAN_ACTIONS.compete, args: { item: itemOf(plan, ref.item)?.id ?? ref.item, ...judgedBy(plan, ref, agent) } };
  }
};

/** The competition's Judges with one entry changed. A vote nobody is left to cast goes back to the Coordinator. */
const judgedBy = (plan: Plan, ref: Extract<LineRef, { item: number; entry: number }>, agent: Assignment | null): Readonly<Record<string, unknown>> => {
  const competition = itemOf(plan, ref.item)?.competition;
  const agents = withEntry(competition?.judge.agents ?? [], ref.entry, agent);
  const person = competition?.judge.person ?? false;
  // The Coordinator judges alone while nobody is named; beside others only where the plan says so.
  const beside = competition !== null && competition !== undefined && competition.judge.agents.length > 0 && competition.judge.coordinator;
  return { judge: { person, coordinator: agents.length === 0 ? !person : beside, agents }, ...(agents.length === 0 ? { strategy: STRATEGIES.coordinator } : {}) };
};

/** The line that decides a part of who works a place, from where the part comes. */
export const lineFrom = (plan: Plan, agent: PlanAgent, from: AssignmentOrigin): LineRef => {
  const { place, item, number } = agent;
  const entry = number ?? 1;
  // A fallback reads its own entry, then the Builder's lines; the plan's own list and the plan's Builder share one origin.
  const names = (line: Assignment | null | undefined) => namedIn(line?.character)?.id === agentCharacterId(agent);
  const isPlansOwn = place === PLAN_PLACES.fallback && from === ASSIGNMENT_ORIGINS.plan && (itemOf(plan, item)?.fallback.length ?? 0) === 0 && names(plan.roles.fallback[entry - 1]);
  if (isPlansOwn) return { place: PLAN_PLACES.fallback, item: null, entry };
  if (from === ASSIGNMENT_ORIGINS.builder) return { place: PLAN_PLACES.builder, item };
  if (from === ASSIGNMENT_ORIGINS.plan) return { place: place === PLAN_PLACES.reviewer ? PLAN_PLACES.reviewer : PLAN_PLACES.builder, item: null };
  return ownLine(agent);
};

const agentCharacterId = (agent: PlanAgent): string | undefined => {
  const missing = agent.problems.flatMap((problem) => ("character" in problem ? [problem.character.id] : []))[0];
  return missing ?? namedIn(agent.character?.value)?.id;
};

/** The line a place has of its own. */
export const ownLine = ({ place, item, number }: Pick<PlanAgent, "place" | "item" | "number">): LineRef => {
  const entry = number ?? 1;
  switch (place) {
    case PLAN_PLACES.coordinator:
      return { place };
    case PLAN_PLACES.anyBuilder:
      return { place, entry };
    case PLAN_PLACES.builder:
    case PLAN_PLACES.reviewer:
      return { place, item };
    case PLAN_PLACES.fallback:
      return { place, item, entry };
    case PLAN_PLACES.candidate:
    case PLAN_PLACES.judge:
      return { place, item: item ?? 0, entry };
  }
};

/** Two references to the same line. */
export const sameLine = (left: LineRef, right: LineRef): boolean => JSON.stringify(left) === JSON.stringify(right);
