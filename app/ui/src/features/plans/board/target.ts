import type { Plan } from "@contracts/plans";
import type { Choice } from "@shared/ui/choices";
import { itemLabel } from "../item-title";

/** What a proposal about a part of the plan can be about: its headings and its items, each once. */
export interface PlanParts {
  readonly headings: Choice[];
  readonly items: Choice[];
}

/** The parts of a plan by what the board calls them: a heading as written, an item by its id, or its number while it has none. */
export const partsOf = (plan: Plan): PlanParts => {
  const items = new Map(plan.items.map((item) => [item.id ?? String(item.number), itemLabel(item)]));
  const headings = new Set(plan.sections.map((section) => section.heading).filter((heading) => !items.has(heading)));
  return { headings: [...headings].map((heading) => ({ value: heading, label: heading })), items: [...items].map(([value, label]) => ({ value, label })) };
};

/** What the part `target` names is called; null when the plan no longer has it. */
export const partName = ({ headings, items }: PlanParts, target: string): string | null => [...headings, ...items].find((part) => part.value === target)?.label ?? null;
