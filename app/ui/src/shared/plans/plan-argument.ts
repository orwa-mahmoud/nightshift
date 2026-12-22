import type { QueryClient } from "@tanstack/react-query";
import { readAlike } from "./plan-name";
import { plansQuery } from "./use-plans";

/** How a call says that a plan nobody has yet is meant. */
export const NEW_PLAN_ARGUMENT = { type: "boolean", description: "Whether a plan of that name is started when none waits. Left out, a name no waiting plan has is refused with the ones that wait." } as const;

/**
 * The name of the plan a call means by `said`: a waiting plan's name, or its key. Any other is
 * refused, unless the call asks for a new plan: a misspelled name never starts one.
 */
export const planMeant = async (client: QueryClient, projectId: string, said: string, newPlan: unknown): Promise<string> => {
  const name = said.trim();
  if (newPlan === true && name !== "") return name;
  const { plans } = await client.query({ ...plansQuery(projectId), staleTime: 0 });
  const found = plans.find((plan) => readAlike(plan.name, name)) ?? plans.find((plan) => plan.key === name);
  if (found !== undefined) return found.name;
  const waiting = plans.length === 0 ? "no plan waits" : `the plans that wait are ${plans.map((plan) => plan.name).join(", ")}`;
  throw new Error(`${name === "" ? "the plan needs a name" : `no waiting plan is called ${name}`}; ${waiting}. To start a new one, give its name with newPlan`);
};
