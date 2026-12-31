import type { Assignment, CompetitionJudge } from "@contracts/plans";
import { isRecord } from "@shared/catalog/arguments";
import { assignmentsGiven } from "@shared/team/assignment-arguments";
import type { Placed } from "@shared/team/role-arguments";

/** How a sentence of an action names the list it changes. */
export const WAITING_PLAN = "a waiting plan";
export const PLAN = { type: "string", description: "The plan's key, as its link and the look-ups give it." } as const;
/** Who a competition's Judges are, as a call names them. */
export const judgeGiven = async (value: unknown, now: readonly Assignment[], placed: Placed): Promise<Partial<CompetitionJudge> | null> => {
  if (!isRecord(value)) return null;
  return { ...(typeof value.person === "boolean" ? { person: value.person } : {}), ...(typeof value.coordinator === "boolean" ? { coordinator: value.coordinator } : {}), ...(value.agents === undefined ? {} : { agents: await assignmentsGiven(value.agents, now, placed) }) };
};
