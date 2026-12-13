import type { DecisionsResponse } from "@contracts/plans";
import { PLAN_PATHS } from "@contracts/plans";
import { QUERY_KEYS } from "@core/constants";
import { queryOptions, useQuery } from "@tanstack/react-query";
import { useMemo } from "react";
import { getJson } from "../api/client";
import { fillPath } from "../api/paths";
import { useProjects } from "../projects/use-projects";
import { DECISION_STATES } from "@contracts/plans";
import type { ProjectDecision } from "./answer";

/** Every decision record of one project, as each screen that lists them reads it. */
export const decisionsQuery = (projectId: string) =>
  queryOptions({ queryKey: QUERY_KEYS.decisions(projectId), queryFn: () => getJson<DecisionsResponse>(fillPath(PLAN_PATHS.decisions, { projectId })) });

/** One project's open decisions, each with the project it belongs to. */
export const useOpenDecisions = (projectId: string): readonly ProjectDecision[] => {
  const projects = useProjects();
  const name = projects.data?.projects.find((project) => project.id === projectId)?.name ?? "";
  const decisions = useQuery(decisionsQuery(projectId));
  return useMemo(
    () => (decisions.data?.decisions ?? []).filter((decision) => decision.state === DECISION_STATES.open && !decision.notice).map((decision) => ({ ...decision, projectId, projectName: name })),
    [decisions.data, projectId, name],
  );
};
