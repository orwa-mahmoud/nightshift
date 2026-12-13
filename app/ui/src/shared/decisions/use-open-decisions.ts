import type { DecisionsResponse } from "@contracts/plans";
import { PLAN_PATHS } from "@contracts/plans";
import { QUERY_KEYS } from "@core/constants";
import { useQuery } from "@tanstack/react-query";
import { useMemo } from "react";
import { getJson } from "../api/client";
import { fillPath } from "../api/paths";
import { useProjects } from "../projects/use-projects";
import { DECISION_OPEN, type ProjectDecision } from "./answer";

/** One project's open decisions, each with the project it belongs to. */
export const useOpenDecisions = (projectId: string): readonly ProjectDecision[] => {
  const projects = useProjects();
  const name = projects.data?.projects.find((project) => project.id === projectId)?.name ?? "";
  const decisions = useQuery({
    queryKey: QUERY_KEYS.decisions(projectId),
    queryFn: () => getJson<DecisionsResponse>(fillPath(PLAN_PATHS.decisions, { projectId })),
  });
  return useMemo(
    () => (decisions.data?.decisions ?? []).filter((decision) => decision.status === DECISION_OPEN).map((decision) => ({ ...decision, projectId, projectName: name })),
    [decisions.data, projectId, name],
  );
};
