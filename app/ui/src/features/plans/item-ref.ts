import type { PlanItemRef } from "@contracts/plans";

/** The argument an action takes for an item of a plan. */
export const ITEM = { type: ["string", "number"], description: "The item: its id, or its place in the list from 1." } as const;

/** The item an action's argument names, read loudly. */
export const refOf = (value: unknown): PlanItemRef => {
  if (typeof value === "number" || (typeof value === "string" && value !== "")) return value;
  throw new Error("item must be an item's id or its place");
};
