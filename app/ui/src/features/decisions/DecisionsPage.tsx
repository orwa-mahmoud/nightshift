import type { ProjectsResponse } from "@contracts/projects";
import { PROJECT_STATES } from "@contracts/projects";
import { API_PATHS } from "@contracts/api";
import { QUERY_KEYS } from "@core/constants";
import { getJson } from "@shared/api/client";
import { QueryState } from "@shared/ui/QueryState";
import { useQuery } from "@tanstack/react-query";
import { DecisionsList, useProjectDecisions } from "./DecisionsList";

/** Every open decision across every ready project, in one list. */
export const DecisionsPage = () => {
  const projects = useQuery({ queryKey: QUERY_KEYS.projects, queryFn: () => getJson<ProjectsResponse>(API_PATHS.projects) });
  const ready = (projects.data?.projects ?? []).filter((project) => project.state === PROJECT_STATES.ready);
  const decisions = useProjectDecisions(ready);
  return (
    <QueryState isPending={projects.isPending || decisions.isPending} error={projects.error ?? decisions.error} onRetry={decisions.refetch}>
      <DecisionsList tableId="decisions-all" decisions={decisions.decisions} plans={[]} showProject />
    </QueryState>
  );
};
