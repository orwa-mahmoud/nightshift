import type { CleanHistoryEntry, CleanPass, CleanRequest, HealthResponse, ProjectHealth, RepairResponse } from "@contracts/health";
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

/** What Cleaner would take in a project, or in one of its runs; null for every run. A preview changes nothing. */
export const previewClean = (projectId: string, run: string | null) => {
  const path = fillPath(HEALTH_PATHS.clean, { projectId });
  return getJson<CleanPass>(run === null ? path : `${path}?${new URLSearchParams({ run }).toString()}`);
};

export const useCleanPreview = (projectId: string, run: string | null) =>
  useQuery({ queryKey: QUERY_KEYS.cleanPreview(projectId, run), queryFn: () => previewClean(projectId, run) });

/** Removes what Cleaner finds now, in one run or, with null, in every run; answers what it did. */
export const applyClean = (projectId: string, run: string | null) =>
  sendJson<CleanPass>(fillPath(HEALTH_PATHS.clean, { projectId }), "POST", (run === null ? {} : { run }) satisfies CleanRequest);

/** Every Cleaner pass the project's runs recorded, newest first. */
export const useCleanHistory = (projectId: string) =>
  useQuery({ queryKey: QUERY_KEYS.cleanHistory(projectId), queryFn: () => getJson<{ entries: CleanHistoryEntry[] }>(fillPath(HEALTH_PATHS.cleanHistory, { projectId })) });
