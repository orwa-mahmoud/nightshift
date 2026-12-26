import type { LabelsResponse } from "@contracts/drafts";
import { DECISION_STATES } from "@contracts/plans";
import { itemWords, type ProjectDecision } from "@shared/decisions/answer";
import { priorityRank } from "@shared/labels/use-labels";
import type { SortValue } from "@shared/table/row-order";
import type { Sort } from "./filters";

/** The column of the table that shows what each sort goes by. */
export const SORT_COLUMNS = {
  parked: "created",
  answered: "answeredAt",
  shift: "shift",
  title: "title",
  state: "state",
  priority: "labels",
  project: "projectName",
  item: "item",
  answer: "answer",
  by: "by",
} as const satisfies Record<Sort, string>;

/** The states in the order a decision goes through them, the ones that wait for an answer first. */
const STATE_ORDER = Object.values(DECISION_STATES);

/** What a decision is sorted by. Its priority goes by its place in the catalog of its own project. */
export const sortValuesOf = (labelsOf: (projectId: string) => LabelsResponse, who: (decision: ProjectDecision) => string): Readonly<Record<Sort, (decision: ProjectDecision) => SortValue>> => ({
  parked: ({ created }) => created || null,
  answered: ({ answeredAt }) => answeredAt || null,
  shift: ({ shift }) => shift || null,
  title: ({ title }) => title,
  state: ({ state }) => STATE_ORDER.indexOf(state),
  priority: ({ projectId, priority }) => priorityRank(labelsOf(projectId).priorities, priority),
  project: ({ projectName }) => projectName,
  item: (decision) => itemWords(decision) || null,
  answer: ({ answer }) => answer || null,
  by: (decision) => who(decision) || null,
});
