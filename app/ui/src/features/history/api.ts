import type { ProjectHistory, UsageFilter, UsageOverview } from "@contracts/history";
import { API_PATHS } from "@contracts/api";
import { QUERY_KEYS } from "@core/constants";
import { getJson } from "@shared/api/client";
import { fillPath } from "@shared/api/paths";
import { keepPreviousData, useQuery } from "@tanstack/react-query";
import { usageQuery } from "./usage-filter";

/** Usage across every project, narrowed by the filter; off while the filter cannot be read yet. */
export const useUsage = (filter: UsageFilter | undefined) =>
  useQuery({
    queryKey: [...QUERY_KEYS.usage, filter ?? null],
    queryFn: ({ signal }) => getJson<UsageOverview>(`${API_PATHS.usage}${usageQuery(filter ?? {})}`, signal),
    enabled: filter !== undefined,
    placeholderData: keepPreviousData,
  });

export const useProjectHistory = (projectId: string) =>
  useQuery({ queryKey: QUERY_KEYS.history(projectId), queryFn: ({ signal }) => getJson<ProjectHistory>(fillPath(API_PATHS.projectHistory, { projectId }), signal) });
