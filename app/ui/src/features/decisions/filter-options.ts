import { itemName, type ProjectDecision } from "@shared/decisions/answer";
import type { Choice } from "@shared/ui/choices";
import type { FilterOptions } from "./DecisionFilterBar";

/** By name, with a number in it read as one: a day's second shift comes before its tenth. */
export const byName = (left: string, right: string): number => left.localeCompare(right, undefined, { numeric: true });

const sorted = (values: Iterable<string>): string[] => [...new Set(values)].filter((value) => value !== "").sort(byName);

/** The items decisions came up in, each once, by the name a person knows it by. */
export const itemsOf = (decisions: readonly ProjectDecision[]): FilterOptions["items"] =>
  [...new Map(decisions.filter((decision) => decision.item !== "").map((decision) => [decision.item, itemName(decision)]))].map(([value, label]) => ({ value, label })).sort((left, right) => byName(left.label, right.label));

/** Names a filter can be set to, each its own label. */
export const named = (values: Iterable<string>): Choice[] => sorted(values).map((value) => ({ value, label: value }));
