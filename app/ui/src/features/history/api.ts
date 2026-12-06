import type { ProjectHistory, UsageOverview } from "@contracts/history";
import { API_PATHS } from "@contracts/api";
import { QUERY_KEYS } from "@core/constants";
import { getJson } from "@shared/api/client";
import { fillPath } from "@shared/api/paths";
import { useQuery } from "@tanstack/react-query";

export const useUsage = () => useQuery({ queryKey: QUERY_KEYS.usage, queryFn: () => getJson<UsageOverview>(API_PATHS.usage) });

export const useProjectHistory = (projectId: string) =>
  useQuery({ queryKey: QUERY_KEYS.history(projectId), queryFn: () => getJson<ProjectHistory>(fillPath(API_PATHS.projectHistory, { projectId })) });
