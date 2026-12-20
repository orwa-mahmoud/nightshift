import type { Plan, PlanAgent, PlanPlace } from "@contracts/plans";
import { PLAN_PLACES } from "@contracts/plans";
import { MODEL_ROLES, type ModelRole } from "@contracts/settings";
import type { ModelChoice } from "@shared/agents/use-agents";
import { createContext, useContext } from "react";
import { type LineRef, ownLine, sameLine } from "./lines";

/** The plan whose agents a screen shows and changes, and what each role can be given. */
export interface PlanInHand {
  readonly projectId: string;
  readonly plan: Plan;
  /** Who each agent would work as; undefined until that is read. */
  readonly agents: readonly PlanAgent[] | undefined;
  /** The models offered for a role, in that role's order. */
  readonly choices: Readonly<Record<typeof MODEL_ROLES.coordinator | typeof MODEL_ROLES.builder | typeof MODEL_ROLES.reviewer, readonly ModelChoice[]>>;
}

const Context = createContext<PlanInHand | null>(null);

export const PlanInHandProvider = Context.Provider;

export const usePlanInHand = (): PlanInHand => {
  const plan = useContext(Context);
  if (plan === null) throw new Error("a plan's agents are shown inside PlanInHandProvider");
  return plan;
};

/** The role whose models a place is offered. */
export const modelRoleOf = (place: PlanPlace): Extract<ModelRole, keyof PlanInHand["choices"]> => {
  if (place === PLAN_PLACES.coordinator) return MODEL_ROLES.coordinator;
  return place === PLAN_PLACES.reviewer || place === PLAN_PLACES.judge ? MODEL_ROLES.reviewer : MODEL_ROLES.builder;
};

/** Who works at a line's own place in the end; undefined for a line that is every item's, and while it is read. */
export const useAgentAt = (ref: LineRef): PlanAgent | undefined => usePlanInHand().agents?.find((agent) => sameLine(ownLine(agent), ref));
