import { DECISION_STATES } from "@contracts/plans";
import { noneNamed, titled } from "@shared/catalog/arguments";
import { decisionKey, isListed, type ProjectDecision } from "@shared/decisions/answer";
import { decisionTitle } from "@shared/decisions/DecisionView";
import { priorityRank } from "@shared/labels/use-labels";
import { projectById, projectsQuery } from "@shared/projects/use-projects";
import type { QueryClient } from "@tanstack/react-query";
import { labelsOf } from "./action-fields";
import { toldOf } from "./told";
import { type Walk, walkNow } from "./walk";

/** The walk under way, or the way to begin one. */
export const walkOpen = (): Walk => {
  const walk = walkNow();
  if (walk === null) throw new Error("nothing is being gone through; start with decision.one-by-one");
  return walk;
};

/** The walk as the agent reads it, from the records as they stand. */
export const told = async (client: QueryClient, walk: Walk, decisions: readonly ProjectDecision[]) => {
  const projects = await client.query(projectsQuery);
  const at = decisions.find((decision) => decisionKey(decision) === walk.at);
  const labels = at === undefined ? undefined : await labelsOf(client, at.projectId);
  return toldOf(walk, decisions, (projectId) => projectById(projects, projectId)?.path ?? "", () => labels?.priorities ?? []);
};

/**
 * The open decisions to go through: the ones named, in that order, or every one that waits, the most urgent first. No work waits
 * for one filed with its shift, so it is gone through when it is named, or when the walk under way already holds it.
 */
export const wantedOf = async (client: QueryClient, decisions: readonly ProjectDecision[], named: readonly string[]): Promise<readonly ProjectDecision[]> => {
  const open = decisions.filter((decision) => decision.state === DECISION_STATES.open && !isListed(decision));
  const isNamed = (decision: ProjectDecision, name: string) => decision.id === name || decisionKey(decision) === name;
  // One answered since is passed by; a name no decision has is a mistake, and says which wait.
  const unknown = named.filter((name) => !decisions.some((decision) => isNamed(decision, name)));
  if (unknown.length > 0) throw noneNamed("open decision", unknown.join(", "), open.map((decision) => titled(decision.id, decisionTitle(decision))));
  if (named.length > 0) return named.flatMap((name) => open.filter((decision) => isNamed(decision, name)));
  const held = new Set(walkNow()?.order);
  const waiting = open.filter((decision) => !decision.archived || held.has(decisionKey(decision)));
  const ranks = new Map(await Promise.all([...new Set(waiting.map((decision) => decision.projectId))].map(async (projectId) => [projectId, (await labelsOf(client, projectId)).priorities] as const)));
  const rank = (decision: ProjectDecision) => priorityRank(ranks.get(decision.projectId) ?? [], decision.priority);
  return waiting.toSorted((left, right) => rank(left) - rank(right));
};
