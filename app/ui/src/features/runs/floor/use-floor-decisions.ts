import type { ProjectDecision } from "@shared/decisions/answer";
import { decisionsQuery } from "@shared/decisions/use-open-decisions";
import { useProjects } from "@shared/projects/use-projects";
import { useQuery } from "@tanstack/react-query";
import { useMemo } from "react";

/**
 * Every decision of one project that is a question, open or answered. A replay lights a decision as
 * it stood then, so one answered since still opens its own record from the floor.
 */
export const useFloorDecisions = (projectId: string): readonly ProjectDecision[] => {
  const projects = useProjects();
  const name = projects.data?.projects.find((project) => project.id === projectId)?.name ?? "";
  const decisions = useQuery(decisionsQuery(projectId));
  return useMemo(
    () => (decisions.data?.decisions ?? []).filter((decision) => !decision.notice).map((decision) => ({ ...decision, projectId, projectName: name })),
    [decisions.data, projectId, name],
  );
};
