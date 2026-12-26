import type { LabelsResponse } from "@contracts/drafts";
import { ANSWERS } from "@shared/decisions/answer";
import { labelsQuery } from "@shared/labels/use-labels";
import type { QueryClient } from "@tanstack/react-query";

/** What an action on a decision takes, told the same way wherever it is asked for. */
export const DECISION = { type: "string", description: "The decision's id, as the look-ups and the page give it." } as const;
/** The parts of an answer. */
export const FIELDS = {
  answer: { type: "string", enum: [...ANSWERS], description: "approve keeps the default; reject undoes it and needs the reason in note; answer is the person's own words in note; later puts it into a draft, its default in force; follow-up adds it to plan; ignore closes it. Rejecting a decision of a finished shift also needs plan or draft: ask the person which, once." },
  note: { type: "string", description: "The person's words: a reason, an answer or a note. Later, a follow-up and a reject of a finished shift put these words into the draft or the plan's item." },
  plan: { type: "string", description: "For a follow-up, or a reject of a finished shift that goes to a plan: the plan it joins, by name." },
  draft: { type: "boolean", description: "For a reject of a finished shift: true puts the correction into a draft. Ask the person whether it goes to a plan or the drafts." },
  priority: { type: "string", description: "Its priority by name, such as Low; empty takes it off. A draft made by later carries it." },
} as const;

/** The names a project gives its priorities and tags. */
export const labelsOf = (client: QueryClient, projectId: string): Promise<LabelsResponse> => client.query(labelsQuery(projectId));
