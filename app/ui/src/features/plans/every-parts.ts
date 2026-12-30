import type { PlanPlace } from "@contracts/plans";
import { PLAN_PLACES } from "@contracts/plans";

/** What a plan says once for all its items, each a line above them. */
export const EVERY_PARTS = { coordinator: "coordinator", builders: "builders", builder: "builder", reviewers: "reviewers", fallback: "fallback", skills: "skills", gates: "gates" } as const;
export type EveryPart = (typeof EVERY_PARTS)[keyof typeof EVERY_PARTS];

/** The line above the items that holds a place no one item names. */
export const everyPartOf = (place: PlanPlace): EveryPart => {
  if (place === PLAN_PLACES.coordinator) return EVERY_PARTS.coordinator;
  if (place === PLAN_PLACES.anyBuilder) return EVERY_PARTS.builders;
  if (place === PLAN_PLACES.reviewer) return EVERY_PARTS.reviewers;
  return place === PLAN_PLACES.fallback ? EVERY_PARTS.fallback : EVERY_PARTS.builder;
};
