import type { ReceiptDocument, RunActionReceipt, RunDetail, RunDiffResponse, RunsResponse } from "@contracts/runs";
import { RUN_PATHS } from "@contracts/runs";
import type { TimelineResponse } from "@contracts/timeline";
import { TIMELINE_PATH } from "@contracts/timeline";
import { QUERY_KEYS } from "@core/constants";
import { getJson, sendJson } from "@shared/api/client";
import { fillPath } from "@shared/api/paths";
import { useQuery } from "@tanstack/react-query";

/** The address of an image in the run's receipts folder, by its path inside that folder. */
export const receiptImageUrl = (projectId: string, runId: string, path: string): string =>
  fillPath(RUN_PATHS.image, { projectId, runId }).replace("*", path.split("/").map(encodeURIComponent).join("/"));

export const useRuns = (projectId: string) =>
  useQuery({ queryKey: QUERY_KEYS.runs(projectId), queryFn: () => getJson<RunsResponse>(fillPath(RUN_PATHS.runs, { projectId })) });

export const useRun = (projectId: string, runId: string) =>
  useQuery({ queryKey: QUERY_KEYS.run(projectId, runId), queryFn: () => getJson<RunDetail>(fillPath(RUN_PATHS.run, { projectId, runId })) });

export const useReceipt = (projectId: string, runId: string, receiptId: string | null) =>
  useQuery({
    queryKey: QUERY_KEYS.receipt(projectId, runId, receiptId ?? ""),
    queryFn: () => getJson<ReceiptDocument>(fillPath(RUN_PATHS.receipt, { projectId, runId, receiptId: receiptId ?? "" })),
    enabled: receiptId !== null,
  });

export const useRunDiff = (projectId: string, runId: string, wanted: boolean) =>
  useQuery({
    queryKey: QUERY_KEYS.runDiff(projectId, runId),
    queryFn: () => getJson<RunDiffResponse>(fillPath(RUN_PATHS.diff, { projectId, runId })),
    enabled: wanted,
  });

export const stopRun = (projectId: string, runId: string, reason: string | null) =>
  sendJson<RunActionReceipt>(fillPath(RUN_PATHS.stop, { projectId, runId }), "POST", reason === null ? {} : { reason });

export const messageRun = (projectId: string, runId: string, text: string) =>
  sendJson<RunActionReceipt>(fillPath(RUN_PATHS.message, { projectId, runId }), "POST", { text });

export const startRun = (projectId: string, plan: string, host: string, model: string | null) =>
  sendJson<RunActionReceipt>(fillPath(RUN_PATHS.runs, { projectId }), "POST", { plan, host, background: true, ...(model === null ? {} : { model }) });

export const useTimeline = (projectId: string, runId: string) =>
  useQuery({ queryKey: QUERY_KEYS.timeline(projectId, runId), queryFn: () => getJson<TimelineResponse>(fillPath(TIMELINE_PATH, { projectId, runId })) });
