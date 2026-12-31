import { ERROR_CODES } from "@contracts/api";
import type { Plan } from "@contracts/plans";
import { ApiError } from "@shared/api/client";
import { isRecord, textArgument } from "@shared/catalog/arguments";
import { planPagePath } from "../paths";

/** What an agent is told of a waiting plan, when it reads one and after it changed one. */
export const namedAs = (projectId: string, plan: Plan) => ({ projectId, planKey: plan.key, plan: plan.name, link: planPagePath(projectId, plan.key) });

const itemTold = ({ number, id, title, state, what, verify, evidence, commit, touches, budget, revision, builder, review, reviewing, reviewRounds, reviewMessage, fallback, competition, repositories }: Plan["items"][number]) => ({ number, id, title, state, what, verify, evidence, commit, touches, budget, revision, builder, review, reviewing, reviewRounds, reviewMessage, fallback, competition, repositories });

/** How the shift works, with the limit in words: an agent reads a bare 0 as no time at all. */
const shiftTold = (shift: Plan["shift"]) => (shift === null ? null : { ...shift, hours: { ...shift.hours, value: shift.hours.value === 0 ? "no limit" : shift.hours.value } });

/** A plan as an agent reads it: its items with their parts, its gates and what it lacks. */
export const toldOf = (projectId: string, plan: Plan) => ({
  ...namedAs(projectId, plan),
  items: plan.items.map(itemTold),
  gates: plan.gates,
  gatesText: plan.gatesText,
  sections: plan.sections.map((section) => section.heading),
  lacks: plan.lacks,
  shift: shiftTold(plan.shift),
  team: plan.team,
  roles: plan.roles,
  repositories: plan.repositories,
});

/** What an agent is told after a change: the item that changed, the others by name, and what the plan lacks now. An agent puts a long answer aside in a file. */
export const changedIn = (projectId: string, plan: Plan, itemId: string | null) => {
  const changed = plan.items.find((item) => itemId !== null && item.id === itemId);
  return { ...namedAs(projectId, plan), ...(changed === undefined ? {} : { changed: itemTold(changed) }), items: plan.items.map(({ number, id, title }) => ({ number, id, title })), gates: plan.gates, lacks: plan.lacks, shift: shiftTold(plan.shift), team: plan.team, roles: plan.roles };
};

/** Why an edit did not go through, with what the part says now when someone changed it since. */
export const explained = (error: unknown): unknown => {
  if (!(error instanceof ApiError) || error.code !== ERROR_CODES.planChanged || !isRecord(error.body)) return error;
  return new ApiError(error.code, error.status, error.path, error, `It now says:\n${textArgument(error.body.now)}`, error.body);
};
