import type { HealthResponse, ProjectHealth, RepairResponse } from "@contracts/health";
import { HEALTH_PATHS } from "@contracts/health";
import { QUERY_KEYS } from "@core/constants";
import { getJson, sendJson } from "@shared/api/client";
import { fillPath } from "@shared/api/paths";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

/** Every listed project's health. Doctor only reads, so asking changes nothing. */
export const useHealth = () => useQuery({ queryKey: QUERY_KEYS.health, queryFn: () => getJson<HealthResponse>(HEALTH_PATHS.all) });

/** One project's health. */
export const useProjectHealth = (projectId: string) =>
  useQuery({ queryKey: QUERY_KEYS.projectHealth(projectId), queryFn: () => getJson<ProjectHealth>(fillPath(HEALTH_PATHS.project, { projectId })) });

export const runRepair = (projectId: string, fix: readonly string[]) => sendJson<RepairResponse>(fillPath(HEALTH_PATHS.repairs, { projectId }), "POST", { fix });

/** Runs one fix a finding names, and shows the project's findings as they stand after it. */
export const useRepair = (projectId: string) => {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (fix: readonly string[]) => runRepair(projectId, fix),
    onSuccess: (response) => {
      queryClient.setQueryData(QUERY_KEYS.projectHealth(projectId), response.health);
      return queryClient.invalidateQueries({ queryKey: QUERY_KEYS.health });
    },
  });
};
