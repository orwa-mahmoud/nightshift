import type { Plan, PlanItem, PlanItemRef } from "@contracts/plans";

/** The argument an action takes for an item of a plan. */
export const ITEM = { type: ["string", "number"], description: "The item: its id, or its place in the list from 1." } as const;

/** The item an action's argument names, read loudly. */
export const refOf = (value: unknown): PlanItemRef => {
  if (typeof value === "number" || (typeof value === "string" && value !== "")) return value;
  throw new Error("item must be an item's id or its place");
};

/** The item of `plan` a call means, by its id or its place; one it does not have is refused with those it has. */
export const itemIn = (plan: Plan, named: PlanItemRef): PlanItem => {
  const found = plan.items.find((item) => item.id === named || item.number === Number(named));
  if (found !== undefined) return found;
  const there = plan.items.length === 0 ? "it has none yet" : `its items are ${plan.items.map((item) => `${String(item.number)}. ${item.title}`).join(", ")}`;
  throw new Error(`the plan has no item ${String(named)}; ${there}`);
};
