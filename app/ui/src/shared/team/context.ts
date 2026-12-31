import type { Plan, PlanAgent, PlanPlace } from "@contracts/plans";
import { COMMIT_POLICIES, PLAN_PLACES } from "@contracts/plans";
import { MODEL_ROLES, type ModelRole } from "@contracts/settings";
import type { ModelChoice } from "@shared/agents/use-agents";
import type { EditedList } from "../plans/edited-list";
import { createContext, useContext } from "react";
import { type LineRef, ownLine, sameLine } from "./lines";

/** What a list says about who works it. */
export type ListAgents = Pick<Plan, "team" | "roles" | "items">;

/** What a list says that names nobody. */
export const NOBODY_NAMED: ListAgents = {
  team: { coordinator: null, onlyDirects: false, builders: null, commits: { value: COMMIT_POLICIES.builders, source: "built-in" } },
  roles: { builder: null, review: [], reviewing: null, reviewRounds: null, reviewMessage: null, fallback: [] },
  items: [],
};

/** The list whose agents a screen shows and changes, and what each role can be given. */
export interface ListInHand {
  readonly projectId: string;
  readonly list: EditedList;
  readonly plan: ListAgents;
  /** Who each agent would work as; undefined until that is read. */
  readonly agents: readonly PlanAgent[] | undefined;
  /** The models offered for a role, in that role's order. */
  readonly choices: Readonly<Record<typeof MODEL_ROLES.coordinator | typeof MODEL_ROLES.builder | typeof MODEL_ROLES.reviewer, readonly ModelChoice[]>>;
}

const Context = createContext<ListInHand | null>(null);

export const ListInHandProvider = Context.Provider;

export const useListInHand = (): ListInHand => {
  const list = useContext(Context);
  if (list === null) throw new Error("a list's agents are shown inside ListInHandProvider");
  return list;
};

/** The role whose models a place is offered. */
export const modelRoleOf = (place: PlanPlace): Extract<ModelRole, keyof ListInHand["choices"]> => {
  if (place === PLAN_PLACES.coordinator) return MODEL_ROLES.coordinator;
  return place === PLAN_PLACES.reviewer || place === PLAN_PLACES.judge ? MODEL_ROLES.reviewer : MODEL_ROLES.builder;
};

/** Who works at a line's own place in the end; undefined for a line that is every item's, and while it is read. */
export const useAgentAt = (ref: LineRef): PlanAgent | undefined => useListInHand().agents?.find((agent) => sameLine(ownLine(agent), ref));
