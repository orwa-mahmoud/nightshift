import type { ExtendRequest, ResumeRequest, RuleChangeRequest, ShiftActionReceipt, ShiftDiffResponse, ShiftsResponse, WaitingChangeAnswer } from "@contracts/shifts";
import { SHIFT_PATHS } from "@contracts/shifts";
import type { TimelineResponse } from "@contracts/timeline";
import { TIMELINE_PATH } from "@contracts/timeline";
import { QUERY_KEYS } from "@core/constants";
import { getJson, sendJson } from "@shared/api/client";
import { fillPath } from "@shared/api/paths";
import { PERSON_CLICK } from "@shared/delegation/api";
import { shiftQuery } from "@shared/records/api";
import { queryOptions, useQueries, useQuery, type UseQueryResult } from "@tanstack/react-query";

export const useShifts = (projectId: string) =>
  useQuery({ queryKey: QUERY_KEYS.shifts(projectId), queryFn: ({ signal }) => getJson<ShiftsResponse>(fillPath(SHIFT_PATHS.shifts, { projectId }), signal) });

export const useShift = (projectId: string, shiftId: string) => useQuery(shiftQuery(projectId, shiftId));

export const useShiftDiff = (projectId: string, shiftId: string) =>
  useQuery({
    queryKey: QUERY_KEYS.shiftDiff(projectId, shiftId),
    queryFn: ({ signal }) => getJson<ShiftDiffResponse>(fillPath(SHIFT_PATHS.diff, { projectId, shiftId }), signal),
  });

export const stopShift = (projectId: string, shiftId: string, reason: string | null) =>
  sendJson<ShiftActionReceipt>(fillPath(SHIFT_PATHS.stop, { projectId, shiftId }), "POST", reason === null ? {} : { reason });

/** Goes on with a paused shift in place. */
export const resumeShift = (projectId: string, shiftId: string, request: ResumeRequest) =>
  sendJson<ShiftActionReceipt>(fillPath(SHIFT_PATHS.resume, { projectId, shiftId }), "POST", request);

/** Files a paused shift for good, what it leaves open carried to the project first. */
export const fileShift = (projectId: string, shiftId: string) => sendJson<ShiftActionReceipt>(fillPath(SHIFT_PATHS.file, { projectId, shiftId }), "POST", {});

export const messageShift = (projectId: string, shiftId: string, text: string) =>
  sendJson<ShiftActionReceipt>(fillPath(SHIFT_PATHS.message, { projectId, shiftId }), "POST", { text });

/** Puts a later deadline to the person, who accepts it on the shift's page. */
export const askToExtend = (projectId: string, shiftId: string, request: ExtendRequest) =>
  sendJson<ShiftActionReceipt>(fillPath(SHIFT_PATHS.extend, { projectId, shiftId }), "POST", request);

/** Moves the deadline later at the person's own click. */
export const extendShift = (projectId: string, shiftId: string, request: ExtendRequest) =>
  sendJson<ShiftActionReceipt>(fillPath(SHIFT_PATHS.extend, { projectId, shiftId }), "POST", request, undefined, PERSON_CLICK);

/** Puts one rule's change to the person, who accepts it on the shift's page. */
export const askToChangeRule = (projectId: string, shiftId: string, request: RuleChangeRequest) =>
  sendJson<ShiftActionReceipt>(fillPath(SHIFT_PATHS.rule, { projectId, shiftId }), "POST", request);

/** The person's own answer to a change an agent asked for. */
export const answerChange = (projectId: string, shiftId: string, changeId: string, answer: WaitingChangeAnswer) =>
  sendJson<ShiftActionReceipt>(fillPath(SHIFT_PATHS.waitingChange, { projectId, shiftId, changeId }), "POST", answer, undefined, PERSON_CLICK);

export const startShift = (projectId: string, plan: string, host: string, model: string | null) =>
  sendJson<ShiftActionReceipt>(fillPath(SHIFT_PATHS.shifts, { projectId }), "POST", { plan, host, background: true, ...(model === null ? {} : { model }) });

const timelineQuery = (projectId: string, shiftId: string) =>
  queryOptions({ queryKey: QUERY_KEYS.timeline(projectId, shiftId), queryFn: ({ signal }) => getJson<TimelineResponse>(fillPath(TIMELINE_PATH, { projectId, shiftId }), signal) });

export const useTimeline = (projectId: string, shiftId: string) => useQuery(timelineQuery(projectId, shiftId));

const readTimelines = (results: readonly UseQueryResult<TimelineResponse>[]): readonly TimelineResponse[] => results.flatMap(({ data }) => (data === undefined ? [] : [data]));

/** The timelines of several shifts, as far as they are read. */
export const useTimelines = (projectId: string, shiftIds: readonly string[]): readonly TimelineResponse[] =>
  useQueries({
    queries: shiftIds.map((shiftId) => timelineQuery(projectId, shiftId)),
    combine: readTimelines,
  });
