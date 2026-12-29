import type { Plan, PlanItem, PlanItemRef } from "@contracts/plans";
import { noneNamed, titled } from "@shared/catalog/arguments";

/** The item of `plan` a call means, by its id or its place; one it does not have is refused with those it has. */
export const itemIn = (plan: Plan, named: PlanItemRef): PlanItem => {
  const found = plan.items.find((item) => item.id === named || item.number === Number(named));
  if (found === undefined) throw noneNamed("item", String(named), plan.items.map((item) => titled(item.id ?? String(item.number), item.title)));
  return found;
};
