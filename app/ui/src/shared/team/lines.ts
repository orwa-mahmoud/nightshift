import type { Assignment, AssignmentOrigin, PlanAgent, PlanAgentEdit, PlanItem, ReviewAssignment, ReviewersSaid } from "@contracts/plans";
import { ASSIGNMENT_ORIGINS, PLAN_PLACES, REVIEW_CHOICES } from "@contracts/plans";
import type { ListAgents } from "./context";
import { namedIn } from "./said";
import { sameValue } from "@core/lists";

/**
 * One line of a plan, or one entry of a line, that says something about an agent. An item's place
 * is its number, null for the plan's line for every item; entries count from 1.
 */
export type LineRef =
  | { readonly place: typeof PLAN_PLACES.coordinator }
  | { readonly place: typeof PLAN_PLACES.anyBuilder; readonly entry: number }
  | { readonly place: typeof PLAN_PLACES.builder; readonly item: number | null }
  | { readonly place: typeof PLAN_PLACES.reviewer | typeof PLAN_PLACES.fallback; readonly item: number | null; readonly entry: number }
  | { readonly place: typeof PLAN_PLACES.candidate | typeof PLAN_PLACES.judge; readonly item: number; readonly entry: number };

const itemOf = (plan: ListAgents, number: number | null): PlanItem | undefined => plan.items.find((item) => item.number === number);

/** Who builds, reviews and takes over by the lines of one item, or of the plan for every item. */
const rolesAt = (plan: ListAgents, item: number | null) => (item === null ? plan.roles : itemOf(plan, item));

/** A review line's agent; null when nobody reviews. */
export const reviewerSaid = (review: ReviewAssignment | null | undefined): Assignment | null => (review === undefined || review === null || review === REVIEW_CHOICES.none ? null : review);

/** The Reviewers a review line names; none where nobody reviews or no line says. */
export const reviewersNamed = (review: ReviewersSaid): readonly Assignment[] => (review === REVIEW_CHOICES.none ? [] : review);

/** Who reviews an item: by its own line, else by the plan's for every item. */
export const reviewersOf = (plan: ListAgents, item: number | null): readonly Assignment[] => {
  const own = rolesAt(plan, item)?.review ?? [];
  return reviewersNamed(own.length === 0 ? plan.roles.review : own);
};

/** One entry of a review line, or that nobody reviews. */
const reviewerAt = (review: ReviewersSaid, entry: number): ReviewAssignment | null => {
  if (review === REVIEW_CHOICES.none) return entry === 1 ? review : null;
  return review[entry - 1] ?? null;
};

/** What a line says now; null when it says nothing. */
export const saidAt = (plan: ListAgents, ref: LineRef): ReviewAssignment | null => {
  switch (ref.place) {
    case PLAN_PLACES.coordinator:
      return plan.team.coordinator;
    case PLAN_PLACES.anyBuilder:
      return plan.team.builders?.seats[ref.entry - 1]?.seat ?? null;
    case PLAN_PLACES.builder:
      return rolesAt(plan, ref.item)?.builder ?? null;
    case PLAN_PLACES.reviewer:
      return reviewerAt(rolesAt(plan, ref.item)?.review ?? [], ref.entry);
    case PLAN_PLACES.fallback:
      return rolesAt(plan, ref.item)?.fallback[ref.entry - 1] ?? null;
    case PLAN_PLACES.candidate:
      return itemOf(plan, ref.item)?.competition?.candidates[ref.entry - 1] ?? null;
    case PLAN_PLACES.judge:
      return itemOf(plan, ref.item)?.competition?.judge.agents[ref.entry - 1] ?? null;
  }
};

/** The lines a place falls back on, the nearest first, as the core reads them. */
export const widerThan = (plan: ListAgents, ref: LineRef): readonly (Assignment | null)[] => {
  switch (ref.place) {
    case PLAN_PLACES.builder:
      return ref.item === null ? [] : [plan.roles.builder];
    case PLAN_PLACES.reviewer:
      return ref.item === null ? [] : [reviewersNamed(plan.roles.review)[ref.entry - 1] ?? null];
    case PLAN_PLACES.candidate:
    case PLAN_PLACES.fallback:
      return ref.item === null ? [plan.roles.builder] : [itemOf(plan, ref.item)?.builder ?? null, plan.roles.builder];
    default:
      return [];
  }
};

/** How many entries the list of a place holds; null for a place that is no list. */
const entriesAt = (plan: ListAgents, ref: LineRef): number | null => {
  switch (ref.place) {
    case PLAN_PLACES.anyBuilder:
      return plan.team.builders?.seats.length ?? 0;
    case PLAN_PLACES.reviewer: {
      const said = rolesAt(plan, ref.item)?.review ?? [];
      return said === REVIEW_CHOICES.none ? 1 : said.length;
    }
    case PLAN_PLACES.fallback:
      return rolesAt(plan, ref.item)?.fallback.length ?? 0;
    case PLAN_PLACES.judge:
      return itemOf(plan, ref.item)?.competition?.judge.agents.length ?? 0;
    default:
      return null;
  }
};

/** The edit that has a line say `next`, null for nothing: the line goes, or the entry leaves its list. It names what was read there, so a change made meanwhile is never written over. */
export const agentEditAt = (plan: ListAgents, ref: LineRef, next: ReviewAssignment | null): Omit<PlanAgentEdit, "op"> => {
  const item = "item" in ref && ref.item !== null ? { item: itemOf(plan, ref.item)?.id ?? ref.item } : {};
  const entries = entriesAt(plan, ref);
  const isNew = "entry" in ref && entries !== null && ref.entry > entries;
  return { at: ref.place, ...item, ...("entry" in ref && !isNew ? { entry: ref.entry } : {}), ...(isNew ? {} : { was: saidAt(plan, ref) }), to: next };
};

/** The line that decides a part of who works a place, from where the part comes. */
export const lineFrom = (plan: ListAgents, agent: PlanAgent, from: AssignmentOrigin): LineRef => {
  const { place, item, number } = agent;
  const entry = number ?? 1;
  // A fallback reads its own entry, then the Builder's lines; the plan's own list and the plan's Builder share one origin.
  const names = (line: Assignment | null | undefined) => namedIn(line?.character)?.id === agentCharacterId(agent);
  const isPlansOwn = place === PLAN_PLACES.fallback && from === ASSIGNMENT_ORIGINS.plan && (itemOf(plan, item)?.fallback.length ?? 0) === 0 && names(plan.roles.fallback[entry - 1]);
  // What nobody names runs as the Coordinator does, and a start's own choice is about the Coordinator.
  if (from === ASSIGNMENT_ORIGINS.coordinator || from === ASSIGNMENT_ORIGINS.command) return { place: PLAN_PLACES.coordinator };
  if (isPlansOwn) return { place: PLAN_PLACES.fallback, item: null, entry };
  if (from === ASSIGNMENT_ORIGINS.builder) return { place: PLAN_PLACES.builder, item };
  if (from === ASSIGNMENT_ORIGINS.plan) return place === PLAN_PLACES.reviewer ? { place, item: null, entry } : { place: PLAN_PLACES.builder, item: null };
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
      return { place, item };
    case PLAN_PLACES.reviewer:
    case PLAN_PLACES.fallback:
      return { place, item, entry };
    case PLAN_PLACES.candidate:
    case PLAN_PLACES.judge:
      return { place, item: item ?? 0, entry };
  }
};

/** Two references to the same line. */
export const sameLine = (left: LineRef, right: LineRef): boolean => sameValue(left, right);
