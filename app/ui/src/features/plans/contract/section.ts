import type { Plan, PlanSection } from "@contracts/plans";
import { plainWords } from "@shared/markdown/parse";

/** The section of the contract that holds the gates. */
export const GATES_HEADING = "Gates";
/** The section of a plan that lists its items; no section of the contract is called that. */
export const ITEMS_HEADING = "Items";

export const NO_SECTION: PlanSection = { heading: "", text: "", revision: "" };

/** Whether two headings name one section, as a person reads them: without their Markdown, in any case. */
export const isSameHeading = (one: string, other: string): boolean => plainWords(one).trim().toLowerCase() === plainWords(other).trim().toLowerCase();

/** One section of a plan's contract as it is now; an empty one when the contract has none by that heading. */
export const sectionOf = (plan: Plan, heading: string): PlanSection => plan.sections.find((section) => isSameHeading(section.heading, heading)) ?? NO_SECTION;
