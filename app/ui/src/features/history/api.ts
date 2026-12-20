import { HEALTH_PATHS, RETENTION_QUERY, type RetentionApplied, type RetentionApplyRequest, type RetentionPreview } from "@contracts/health";
import type { UsageFilter, UsageOverview } from "@contracts/history";
import { API_PATHS } from "@contracts/api";
import { QUERY_KEYS } from "@core/constants";
import { getJson, sendJson } from "@shared/api/client";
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

/** Which summarized shifts' own records may go, each summary checked against them; read anew every time it is asked. Changes nothing. */
export const useOriginals = (projectId: string, enabled: boolean) =>
  useQuery({
    queryKey: QUERY_KEYS.originals(projectId),
    queryFn: ({ signal }) => getJson<RetentionPreview>(`${fillPath(HEALTH_PATHS.retention, { projectId })}?${RETENTION_QUERY.condensed}=1`, signal),
    enabled,
    gcTime: 0,
  });

/** Deletes exactly the approved shifts' own records, each checked again first; answers what went and what was left. */
export const deleteOriginals = (projectId: string, approved: RetentionApplyRequest["approved"]) =>
  sendJson<RetentionApplied>(fillPath(HEALTH_PATHS.retention, { projectId }), "POST", { condensed: true, approved } satisfies RetentionApplyRequest);
