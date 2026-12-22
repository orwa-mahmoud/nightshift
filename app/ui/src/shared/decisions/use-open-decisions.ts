import type { DecisionsResponse } from "@contracts/plans";
import { PLAN_PATHS } from "@contracts/plans";
import type { ShiftDetail } from "@contracts/shifts";
import { QUERY_KEYS } from "@core/constants";
import { queryOptions, useQuery } from "@tanstack/react-query";
import { useMemo } from "react";
import { getJson } from "../api/client";
import { fillPath } from "../api/paths";
import { projectById, useProjects } from "../projects/use-projects";
import type { ProjectDecision } from "./answer";

/** Every decision record of one project, as each screen that lists them reads it. */
export const decisionsQuery = (projectId: string) =>
  queryOptions({ queryKey: QUERY_KEYS.decisions(projectId), queryFn: ({ signal }) => getJson<DecisionsResponse>(fillPath(PLAN_PATHS.decisions, { projectId }), signal) });

/** Whether the record at `path`, named from the records folder, is one of the shift's own. A filed shift can have the name of a live one. */
const isKeptWith = ({ id, archive }: Pick<ShiftDetail, "id" | "archive">, path: string): boolean => (archive === null ? path.startsWith(`shifts/${id}/`) : path.includes(`/${archive}/`));

/** The notices kept with one shift's own records, dismissed ones included, newest first. */
export const useShiftNotices = (projectId: string, { id, archive }: Pick<ShiftDetail, "id" | "archive">): readonly ProjectDecision[] => {
  const projects = useProjects();
  const name = projectById(projects.data, projectId)?.name ?? "";
  const decisions = useQuery(decisionsQuery(projectId));
  return useMemo(
    () => (decisions.data?.decisions ?? []).filter((decision) => decision.notice && isKeptWith({ id, archive }, decision.path)).map((decision) => ({ ...decision, projectId, projectName: name })).sort((left, right) => right.created.localeCompare(left.created)),
    [decisions.data, projectId, name, id, archive],
  );
};

/**
 * Every decision of one project that is a question, never a notice, open or answered, each with the
 * project it belongs to. A shift names decisions answered since, and each still opens its own record.
 */
export const useProjectQuestions = (projectId: string): readonly ProjectDecision[] => {
  const projects = useProjects();
  const name = projectById(projects.data, projectId)?.name ?? "";
  const decisions = useQuery(decisionsQuery(projectId));
  return useMemo(() => (decisions.data?.decisions ?? []).filter((decision) => !decision.notice).map((decision) => ({ ...decision, projectId, projectName: name })), [decisions.data, projectId, name]);
};
