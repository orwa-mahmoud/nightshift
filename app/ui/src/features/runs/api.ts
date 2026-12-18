import type { RunActionReceipt, RunDiffResponse, RunsResponse } from "@contracts/runs";
import { RUN_PATHS } from "@contracts/runs";
import type { TimelineResponse } from "@contracts/timeline";
import { TIMELINE_PATH } from "@contracts/timeline";
import { QUERY_KEYS } from "@core/constants";
import { getJson, sendJson } from "@shared/api/client";
import { fillPath } from "@shared/api/paths";
import { runQuery } from "@shared/records/api";
import { useQuery } from "@tanstack/react-query";

export const useRuns = (projectId: string) =>
  useQuery({ queryKey: QUERY_KEYS.runs(projectId), queryFn: ({ signal }) => getJson<RunsResponse>(fillPath(RUN_PATHS.runs, { projectId }), signal) });

export const useRun = (projectId: string, runId: string) => useQuery(runQuery(projectId, runId));

export const useRunDiff = (projectId: string, runId: string) =>
  useQuery({
    queryKey: QUERY_KEYS.runDiff(projectId, runId),
    queryFn: ({ signal }) => getJson<RunDiffResponse>(fillPath(RUN_PATHS.diff, { projectId, runId }), signal),
  });

export const stopRun = (projectId: string, runId: string, reason: string | null) =>
  sendJson<RunActionReceipt>(fillPath(RUN_PATHS.stop, { projectId, runId }), "POST", reason === null ? {} : { reason });

export const messageRun = (projectId: string, runId: string, text: string) =>
  sendJson<RunActionReceipt>(fillPath(RUN_PATHS.message, { projectId, runId }), "POST", { text });

export const startRun = (projectId: string, plan: string, host: string, model: string | null) =>
  sendJson<RunActionReceipt>(fillPath(RUN_PATHS.runs, { projectId }), "POST", { plan, host, background: true, ...(model === null ? {} : { model }) });

export const useTimeline = (projectId: string, runId: string) =>
  useQuery({ queryKey: QUERY_KEYS.timeline(projectId, runId), queryFn: ({ signal }) => getJson<TimelineResponse>(fillPath(TIMELINE_PATH, { projectId, runId }), signal) });
