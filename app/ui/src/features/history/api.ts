import { HEALTH_PATHS, RETENTION_QUERY, type RetentionApplied, type RetentionApplyRequest, type RetentionPreview } from "@contracts/health";
import { PROJECT_COMPUTER_USE_PATH, type ProjectComputerUse } from "@contracts/computer-use";
import type { UsageFilter, UsageOverview } from "@contracts/history";
import { API_PATHS } from "@contracts/api";
import { QUERY_KEYS } from "@core/constants";
import { getJson, getJsonIfKnown, sendJson } from "@shared/api/client";
import { fillPath } from "@shared/api/paths";
import { COMPUTER_USE_EVERY_MS, computerOf } from "@shared/computer-use/figures";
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

/** The answer with whatever its core leaves out read as unknown: the screens can be newer than the core that serves them. */
const completeUse = (answer: Partial<ProjectComputerUse>): ProjectComputerUse => ({
  recording: answer.recording ?? true,
  now: answer.now ?? null,
  disk: answer.disk ?? null,
  shifts: answer.shifts ?? [],
  computer: computerOf(answer),
});

/** What a project's shifts use of the computer; null from an older core, which has no such answer. */
export const readProjectComputerUse = async (projectId: string, signal?: AbortSignal): Promise<ProjectComputerUse | null> => {
  const answer = await getJsonIfKnown<Partial<ProjectComputerUse>>(fillPath(PROJECT_COMPUTER_USE_PATH, { projectId }), signal);
  return answer === null ? null : completeUse(answer);
};

/** What a project's shifts use of the computer; `live` has it read again and again, for as long as the core knows it. */
export const useProjectComputerUse = (projectId: string, live: boolean) =>
  useQuery({
    queryKey: QUERY_KEYS.projectComputerUse(projectId),
    queryFn: ({ signal }) => readProjectComputerUse(projectId, signal),
    refetchInterval: ({ state }) => (live && state.data !== null ? COMPUTER_USE_EVERY_MS : false),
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
