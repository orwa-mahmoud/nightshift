import { seatText } from "@contracts/agents";
import type { Plan, PlanAgent } from "@contracts/plans";
import { ASSIGNMENT_ORIGINS, PLAN_PLACES } from "@contracts/plans";
import { seatSaid } from "@shared/team/said";
import { seatOfAgent } from "@shared/team/use-words";

const coordinatorOf = (agents: readonly PlanAgent[] | undefined): PlanAgent | undefined => agents?.find((agent) => agent.place === PLAN_PLACES.coordinator);

/**
 * The agent a plan's shift starts on, as a picker value: its Coordinator as it would work, so a
 * model its character prefers is the one shown, else the one its contract names for every item.
 */
export const planSeatOf = (plan: Plan | undefined, agents: readonly PlanAgent[] | undefined): string | null => {
  const coordinator = coordinatorOf(agents);
  const named = coordinator === undefined || coordinator.host?.from === ASSIGNMENT_ORIGINS.project ? null : seatOfAgent(coordinator);
  const seat = named ?? seatSaid(plan?.team.coordinator) ?? seatSaid(plan?.roles.builder);
  return seat === null ? null : seatText(seat);
};

/** The project's default Coordinator, as a picker value, for a plan that leaves its own to it. */
export const projectSeatOf = (agents: readonly PlanAgent[] | undefined): string | null => {
  const coordinator = coordinatorOf(agents);
  const seat = coordinator?.host?.from === ASSIGNMENT_ORIGINS.project ? seatOfAgent(coordinator) : null;
  return seat === null ? null : seatText(seat);
};

/** Says why an agent is picked already when a plan is started, or that one has to be. */
export const startSeatHint = (planSeat: string | null, projectSeat: string | null) => {
  if (planSeat !== null) return "start.hostFromPlan";
  return projectSeat === null ? "start.hostHint" : "start.hostFromProject";
};
