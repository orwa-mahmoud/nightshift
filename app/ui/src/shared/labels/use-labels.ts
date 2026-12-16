import type { Label, LabelsResponse } from "@contracts/drafts";
import { DRAFT_PATHS } from "@contracts/drafts";
import { QUERY_KEYS } from "@core/constants";
import { useQuery } from "@tanstack/react-query";
import { getJson } from "../api/client";
import { fillPath } from "../api/paths";

const NONE: LabelsResponse = { priorities: [], tags: [] };

/** The priorities and tags a project's records can carry, in their catalogs' order; none while they are read. */
export const useLabels = (projectId: string): LabelsResponse => {
  const labels = useQuery({ queryKey: QUERY_KEYS.labels(projectId), queryFn: ({ signal }) => getJson<LabelsResponse>(fillPath(DRAFT_PATHS.labels, { projectId }), signal) });
  return labels.data ?? NONE;
};

/** The name people read for a label's key: the key itself when its catalog no longer holds it. */
export const labelName = (labels: readonly Label[], key: string): string => labels.find((label) => label.key === key)?.name ?? key;

/** Where a priority comes in the order; one its catalog does not hold comes after them, and none comes last. */
export const priorityRank = (labels: readonly Label[], key: string | null): number => {
  if (key === null) return labels.length + 1;
  const at = labels.findIndex((label) => label.key === key);
  return at < 0 ? labels.length : at;
};

/** The choices a picker offers: each label by its name, a hidden one only when `kept` already holds it. */
export const labelChoices = (labels: readonly Label[], kept: readonly string[] = []): { value: string; label: string }[] => [
  ...labels.filter((label) => !label.hidden || kept.includes(label.key)).map((label) => ({ value: label.key, label: label.name })),
  ...kept.filter((key) => key !== "" && !labels.some((label) => label.key === key)).map((key) => ({ value: key, label: key })),
];
