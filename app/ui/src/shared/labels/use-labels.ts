import type { Label, LabelsResponse } from "@contracts/drafts";
import { DRAFT_PATHS } from "@contracts/drafts";
import { QUERY_KEYS } from "@core/constants";
import { queryOptions, useQueries } from "@tanstack/react-query";
import { useCallback, useMemo } from "react";
import { getJson } from "../api/client";
import { fillPath } from "../api/paths";
import { noneNamed } from "../catalog/arguments";

const NONE: LabelsResponse = { priorities: [], tags: [] };

/** What a filter holds for a record that carries no label; no label's key can be this. */
export const NOT_SET = "-";

const merged = (lists: readonly (readonly Label[])[]): Label[] => {
  const all = new Map<string, Label>();
  for (const label of lists.flat()) if (!all.has(label.key)) all.set(label.key, label);
  return [...all.values()];
};

/** The labels of several projects together, each once, in their catalogs' order. */
export const allLabels = (read: readonly LabelsResponse[]): LabelsResponse => ({ priorities: merged(read.map((labels) => labels.priorities)), tags: merged(read.map((labels) => labels.tags)) });

export const labelsQuery = (projectId: string) => queryOptions({ queryKey: QUERY_KEYS.labels(projectId), queryFn: ({ signal }) => getJson<LabelsResponse>(fillPath(DRAFT_PATHS.labels, { projectId }), signal) });

/**
 * The key of the label `said` names, by its key or its name in any case; one that names none says
 * which there are. A label the record carries already stays, also once its catalog lost it.
 */
export const labelKeyOf = (labels: readonly Label[], said: string, what: string, carried: readonly (string | null)[] = []): string => {
  if (said === "" || carried.includes(said)) return said;
  const found = labels.find((label) => [label.key, label.name].some((word) => word.toLowerCase() === said.trim().toLowerCase()));
  if (found === undefined) throw noneNamed(what, said, labels.map((label) => label.name));
  return found.key;
};

/** What each project's labels were read as; the same list again while nothing in it changed. */
const labelsRead = (results: readonly { readonly data: LabelsResponse | undefined }[]) => results.map((result) => result.data);

/** The priorities and tags each of the projects can carry, in their catalogs' order, and all of them together for a filter. */
export const useLabelsOf = (projectIds: readonly string[]) => {
  const read = useQueries({ queries: projectIds.map(labelsQuery), combine: labelsRead });
  const byProject = useMemo(() => new Map(projectIds.map((projectId, index) => [projectId, read[index] ?? NONE])), [projectIds.join("|"), read]);
  const all = useMemo(() => allLabels([...byProject.values()]), [byProject]);
  const of = useCallback((projectId: string): LabelsResponse => byProject.get(projectId) ?? NONE, [byProject]);
  return { of, all };
};

/** The priorities and tags one project's records can carry; none while they are read. */
export const useLabels = (projectId: string): LabelsResponse => useLabelsOf([projectId]).of(projectId);

/** The name people read for a label's key: the key itself when its catalog no longer holds it. */
export const labelName = (labels: readonly Label[], key: string): string => labels.find((label) => label.key === key)?.name ?? key;

/** The colour a label wears; gray when it names none or its catalog no longer holds it. */
export const labelColour = (labels: readonly Label[], key: string): string => {
  const colour = labels.find((label) => label.key === key)?.color ?? "";
  return colour === "" ? "gray" : colour;
};

/** Where a priority comes in the order; one its catalog does not hold comes after them, and none comes last. */
export const priorityRank = (labels: readonly Label[], key: string | null): number => {
  if (key === null) return labels.length + 1;
  const at = labels.findIndex((label) => label.key === key);
  return at < 0 ? labels.length : at;
};

/** The choices a picker offers: each label by its name, a hidden one only when `kept` already holds it, and any key a record still carries. */
export const labelChoices = (labels: readonly Label[], kept: readonly string[] = []): { value: string; label: string }[] => [
  ...labels.filter((label) => !label.hidden || kept.includes(label.key)).map((label) => ({ value: label.key, label: label.name })),
  ...[...new Set(kept)].filter((key) => key !== "" && key !== NOT_SET && !labels.some((label) => label.key === key)).map((key) => ({ value: key, label: key })),
];

/** A record that can carry labels. */
export interface Labelled {
  readonly priority: string | null;
  readonly tags: readonly string[];
}

/** The priorities and the tags a list is narrowed to; an empty list narrows nothing. */
export interface LabelFilter {
  readonly priorities: readonly string[];
  readonly tags: readonly string[];
}

/** Whether a record is one the filter asks for: any of its priorities, and any of its tags. */
export const matchesLabels = (record: Labelled, filter: LabelFilter): boolean =>
  (filter.priorities.length === 0 || filter.priorities.includes(record.priority ?? NOT_SET)) &&
  (filter.tags.length === 0 || (record.tags.length === 0 ? filter.tags.includes(NOT_SET) : record.tags.some((tag) => filter.tags.includes(tag))));

/** A filter's keys as its address keeps them, and back. */
export const keysText = (keys: readonly string[]): string => keys.join(",");
export const keysOf = (text: string): string[] => text.split(",").filter((key) => key !== "");
