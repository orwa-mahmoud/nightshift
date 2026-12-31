import type { PlanTeam } from "@contracts/plans";
import type { ShiftDetail } from "@contracts/shifts";

/** Who the list of a shift names for every item; null when the core does not send all of it. */
export const teamOf = ({ planned }: ShiftDetail): PlanTeam | null => {
  if (planned?.commits === undefined || planned.onlyDirects === undefined) return null;
  const { coordinator, onlyDirects, builders, commits } = planned;
  return { coordinator, onlyDirects, builders, commits };
};
