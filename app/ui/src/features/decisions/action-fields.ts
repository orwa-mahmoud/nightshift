import type { LabelsResponse } from "@contracts/drafts";
import { ANSWERS } from "@shared/decisions/answer";
import { labelsQuery } from "@shared/labels/use-labels";
import type { QueryClient } from "@tanstack/react-query";

/** What an action on a decision takes, told the same way wherever it is asked for. */
export const DECISION = { type: "string", description: "The decision's id, as the look-ups and the page give it." } as const;
/** The parts of an answer. */
export const FIELDS = {
  answer: { type: "string", enum: [...ANSWERS], description: "approve keeps the default; reject undoes it and needs the reason in note; answer is the person's own words in note; later puts it into a draft, its default in force; follow-up adds it to plan; ignore closes it." },
  note: { type: "string", description: "The person's words: a reason, an answer or a note." },
  plan: { type: "string", description: "For a follow-up: the plan it joins, by name." },
  priority: { type: "string", description: "Its priority by name, such as Low; empty takes it off. A draft made by later carries it." },
} as const;

/** The names a project gives its priorities and tags. */
export const labelsOf = (client: QueryClient, projectId: string): Promise<LabelsResponse> => client.query(labelsQuery(projectId));
