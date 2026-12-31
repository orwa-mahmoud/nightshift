import type { PlanSection } from "@contracts/plans";
import { plainWords } from "@shared/markdown/parse";

export const NO_SECTION: PlanSection = { heading: "", text: "", revision: "" };

/** Whether two headings name one section, as a person reads them: without their Markdown, in any case. */
export const isSameHeading = (one: string, other: string): boolean => plainWords(one).trim().toLowerCase() === plainWords(other).trim().toLowerCase();
