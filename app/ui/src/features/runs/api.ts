import type { ExtendRequest, RuleChangeRequest, ShiftActionReceipt, ShiftDiffResponse, ShiftsResponse, WaitingChangeAnswer } from "@contracts/shifts";
import { SHIFT_PATHS } from "@contracts/shifts";
import type { TimelineResponse } from "@contracts/timeline";
import { TIMELINE_PATH } from "@contracts/timeline";
import { QUERY_KEYS } from "@core/constants";
import { getJson, sendJson } from "@shared/api/client";
import { fillPath } from "@shared/api/paths";
import { PERSON_CLICK } from "@shared/delegation/api";
import { runQuery } from "@shared/records/api";
import { useQuery } from "@tanstack/react-query";

export const useRuns = (projectId: string) =>
  useQuery({ queryKey: QUERY_KEYS.runs(projectId), queryFn: ({ signal }) => getJson<ShiftsResponse>(fillPath(SHIFT_PATHS.shifts, { projectId }), signal) });

export const useRun = (projectId: string, shiftId: string) => useQuery(runQuery(projectId, shiftId));

export const useRunDiff = (projectId: string, shiftId: string) =>
  useQuery({
    queryKey: QUERY_KEYS.runDiff(projectId, shiftId),
    queryFn: ({ signal }) => getJson<ShiftDiffResponse>(fillPath(SHIFT_PATHS.diff, { projectId, shiftId }), signal),
  });

export const stopRun = (projectId: string, shiftId: string, reason: string | null) =>
  sendJson<ShiftActionReceipt>(fillPath(SHIFT_PATHS.stop, { projectId, shiftId }), "POST", reason === null ? {} : { reason });

export const messageRun = (projectId: string, shiftId: string, text: string) =>
  sendJson<ShiftActionReceipt>(fillPath(SHIFT_PATHS.message, { projectId, shiftId }), "POST", { text });

/** Puts a later deadline to the person, who accepts it on the shift's page. */
export const askToExtend = (projectId: string, shiftId: string, request: ExtendRequest) =>
  sendJson<ShiftActionReceipt>(fillPath(SHIFT_PATHS.extend, { projectId, shiftId }), "POST", request);

/** Puts one rule's change to the person, who accepts it on the shift's page. */
export const askToChangeRule = (projectId: string, shiftId: string, request: RuleChangeRequest) =>
  sendJson<ShiftActionReceipt>(fillPath(SHIFT_PATHS.rule, { projectId, shiftId }), "POST", request);

/** The person's own answer to a change an agent asked for. */
export const answerChange = (projectId: string, shiftId: string, changeId: string, answer: WaitingChangeAnswer) =>
  sendJson<ShiftActionReceipt>(fillPath(SHIFT_PATHS.waitingChange, { projectId, shiftId, changeId }), "POST", answer, undefined, PERSON_CLICK);

export const startRun = (projectId: string, plan: string, host: string, model: string | null) =>
  sendJson<ShiftActionReceipt>(fillPath(SHIFT_PATHS.shifts, { projectId }), "POST", { plan, host, background: true, ...(model === null ? {} : { model }) });

export const useTimeline = (projectId: string, shiftId: string) =>
  useQuery({ queryKey: QUERY_KEYS.timeline(projectId, shiftId), queryFn: ({ signal }) => getJson<TimelineResponse>(fillPath(TIMELINE_PATH, { projectId, shiftId }), signal) });
