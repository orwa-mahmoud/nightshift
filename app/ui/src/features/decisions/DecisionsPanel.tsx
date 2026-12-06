import type { PlansResponse } from "@contracts/plans";
import { PLAN_PATHS } from "@contracts/plans";
import type { ProjectsResponse } from "@contracts/projects";
import { API_PATHS } from "@contracts/api";
import { QUERY_KEYS } from "@core/constants";
import { getJson } from "@shared/api/client";
import { fillPath } from "@shared/api/paths";
import { QueryState } from "@shared/ui/QueryState";
import { useQuery } from "@tanstack/react-query";
import { DecisionsList, useProjectDecisions } from "./DecisionsList";

/** One project's open decisions and notices. */
export const DecisionsPanel = ({ projectId }: Readonly<{ projectId: string }>) => {
  const projects = useQuery({ queryKey: QUERY_KEYS.projects, queryFn: () => getJson<ProjectsResponse>(API_PATHS.projects) });
  const project = projects.data?.projects.filter((candidate) => candidate.id === projectId) ?? [];
  const decisions = useProjectDecisions(project);
  const plans = useQuery({ queryKey: QUERY_KEYS.plans(projectId), queryFn: () => getJson<PlansResponse>(fillPath(PLAN_PATHS.plans, { projectId })) });
  return (
    <QueryState isPending={projects.isPending || decisions.isPending} error={projects.error ?? decisions.error} onRetry={decisions.refetch}>
      <DecisionsList tableId={`decisions-${projectId}`} decisions={decisions.decisions} plans={(plans.data?.plans ?? []).map((plan) => plan.name)} showProject={false} />
    </QueryState>
  );
};
