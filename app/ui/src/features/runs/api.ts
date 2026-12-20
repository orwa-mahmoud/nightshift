import type { ExtendRequest, RuleChangeRequest, RunActionReceipt, RunDiffResponse, RunsResponse, WaitingChangeAnswer } from "@contracts/runs";
import { RUN_PATHS } from "@contracts/runs";
import type { TimelineResponse } from "@contracts/timeline";
import { TIMELINE_PATH } from "@contracts/timeline";
import { QUERY_KEYS } from "@core/constants";
import { getJson, sendJson } from "@shared/api/client";
import { fillPath } from "@shared/api/paths";
import { PERSON_CLICK } from "@shared/delegation/api";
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

/** Puts a later deadline to the person, who accepts it on the shift's page. */
export const askToExtend = (projectId: string, runId: string, request: ExtendRequest) =>
  sendJson<RunActionReceipt>(fillPath(RUN_PATHS.extend, { projectId, runId }), "POST", request);

/** Puts one rule's change to the person, who accepts it on the shift's page. */
export const askToChangeRule = (projectId: string, runId: string, request: RuleChangeRequest) =>
  sendJson<RunActionReceipt>(fillPath(RUN_PATHS.rule, { projectId, runId }), "POST", request);

/** The person's own answer to a change an agent asked for. */
export const answerChange = (projectId: string, runId: string, changeId: string, answer: WaitingChangeAnswer) =>
  sendJson<RunActionReceipt>(fillPath(RUN_PATHS.waitingChange, { projectId, runId, changeId }), "POST", answer, undefined, PERSON_CLICK);

export const startRun = (projectId: string, plan: string, host: string, model: string | null) =>
  sendJson<RunActionReceipt>(fillPath(RUN_PATHS.runs, { projectId }), "POST", { plan, host, background: true, ...(model === null ? {} : { model }) });

export const useTimeline = (projectId: string, runId: string) =>
  useQuery({ queryKey: QUERY_KEYS.timeline(projectId, runId), queryFn: ({ signal }) => getJson<TimelineResponse>(fillPath(TIMELINE_PATH, { projectId, runId }), signal) });
