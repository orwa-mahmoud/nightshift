import type { ComputerUse } from "@contracts/computer-use";
import { COMPUTER_USE_PATH } from "@contracts/computer-use";
import type { PlanAgentsResponse } from "@contracts/plans";
import type { ArchiveRequest, DeleteShiftRequest, ExtendRequest, ResumeRequest, RuleChangeRequest, ShiftActionReceipt, ShiftDeletePreview, ShiftDetail, ShiftDiffResponse, ShiftEdit, ShiftItemToPlan, StopRequest, WaitingChangeAnswer, ItemChanges, ShiftContract } from "@contracts/shifts";
import { SHIFT_PATHS } from "@contracts/shifts";
import type { TimelineResponse } from "@contracts/timeline";
import { type Night, nightOf } from "./night";
import { TIMELINE_PATH } from "@contracts/timeline";
import { QUERY_KEYS } from "@core/constants";
import { getJson, getJsonIfKnown, sendJson } from "@shared/api/client";
import { fillPath } from "@shared/api/paths";
import { COMPUTER_USE_EVERY_MS } from "@shared/computer-use/figures";
import { clickOf, PERSON_CLICK } from "@shared/delegation/api";
import { shiftQuery, shiftsQuery } from "@shared/records/api";
import { queryOptions, useQueries, useQuery, type UseQueryResult } from "@tanstack/react-query";
import { completeUse } from "./computer-use";

export const useShifts = (projectId: string) => useQuery(shiftsQuery(projectId));

export const useShift = (projectId: string, shiftId: string) => useQuery(shiftQuery(projectId, shiftId));

export const useShiftDiff = (projectId: string, shiftId: string) =>
  useQuery({
    queryKey: QUERY_KEYS.shiftDiff(projectId, shiftId),
    queryFn: ({ signal }) => getJson<ShiftDiffResponse>(fillPath(SHIFT_PATHS.diff, { projectId, shiftId }), signal),
  });

/** What a shift uses of the computer; null from an older core, which has no such answer. */
export const readComputerUse = async (projectId: string, shiftId: string, signal?: AbortSignal): Promise<ComputerUse | null> => {
  const answer = await getJsonIfKnown<Partial<ComputerUse>>(fillPath(COMPUTER_USE_PATH, { projectId, shiftId }), signal);
  return answer === null ? null : completeUse(answer);
};

/** What a shift uses of the computer, read again for as long as it is `live`. */
export const useComputerUse = (projectId: string, shiftId: string, { enabled, live }: Readonly<{ enabled: boolean; live: boolean }>) =>
  useQuery({
    queryKey: QUERY_KEYS.computerUse(projectId, shiftId),
    queryFn: ({ signal }) => readComputerUse(projectId, shiftId, signal),
    enabled,
    refetchInterval: ({ state }) => (live && state.data !== null ? COMPUTER_USE_EVERY_MS : false),
  });

export const stopShift = (projectId: string, shiftId: string, request: StopRequest) =>
  sendJson<ShiftActionReceipt>(fillPath(SHIFT_PATHS.stop, { projectId, shiftId }), "POST", request);

/** Goes on with a paused shift in place. */
export const resumeShift = (projectId: string, shiftId: string, request: ResumeRequest, byPerson: boolean) =>
  sendJson<ShiftActionReceipt>(fillPath(SHIFT_PATHS.resume, { projectId, shiftId }), "POST", request, undefined, clickOf(byPerson));

/** Files a finished or paused shift for good, with what was chosen about the work it leaves open. */
export const fileShift = (projectId: string, shiftId: string, request: ArchiveRequest) => sendJson<ShiftActionReceipt>(fillPath(SHIFT_PATHS.file, { projectId, shiftId }), "POST", request);

/** Marks an open item of a paused shift as already done at the owner's own click, or takes that mark back. */
export const markItemDone = (projectId: string, shiftId: string, itemId: string, takeBack: boolean) =>
  sendJson<ShiftActionReceipt>(fillPath(SHIFT_PATHS.itemAlreadyDone, { projectId, shiftId, itemId }), "POST", { takeBack }, undefined, PERSON_CLICK);

/** What deleting a paused shift would take and what would stay, read anew each time the window opens. */
export const deletePreviewQuery = (projectId: string, shiftId: string) =>
  queryOptions({
    queryKey: QUERY_KEYS.shiftDeletion(projectId, shiftId),
    queryFn: ({ signal }) => getJson<ShiftDeletePreview>(fillPath(SHIFT_PATHS.deletePreview, { projectId, shiftId }), signal),
    staleTime: 0,
    gcTime: 0,
  });

/** Deletes a shift at the owner's own click, with only the worktrees and branches it names. */
export const deleteShift = (projectId: string, shiftId: string, request: DeleteShiftRequest) =>
  sendJson<ShiftActionReceipt>(fillPath(SHIFT_PATHS.deleteShift, { projectId, shiftId }), "POST", request, undefined, PERSON_CLICK);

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

/** A shift's timeline as every page, scene and answer reads it. */
export const readNight = async (projectId: string, shiftId: string, signal?: AbortSignal): Promise<Night> =>
  nightOf(await getJson<TimelineResponse>(fillPath(TIMELINE_PATH, { projectId, shiftId }), signal));

const timelineQuery = (projectId: string, shiftId: string) =>
  queryOptions({ queryKey: QUERY_KEYS.timeline(projectId, shiftId), queryFn: ({ signal }) => readNight(projectId, shiftId, signal) });

export const useTimeline = (projectId: string, shiftId: string) => useQuery(timelineQuery(projectId, shiftId));

const readTimelines = (results: readonly UseQueryResult<Night>[]): readonly Night[] => results.flatMap(({ data }) => (data === undefined ? [] : [data]));

/** The timelines of several shifts, as far as they are read. */
export const useTimelines = (projectId: string, shiftIds: readonly string[]): readonly Night[] =>
  useQueries({
    queries: shiftIds.map((shiftId) => timelineQuery(projectId, shiftId)),
    combine: readTimelines,
  });

/** The contract and the gates of a shift, with every change of them. */
export const readShiftContract = (projectId: string, shiftId: string, signal?: AbortSignal) => getJson<ShiftContract>(fillPath(SHIFT_PATHS.contract, { projectId, shiftId }), signal);

export const useShiftContract = (projectId: string, shiftId: string, enabled: boolean) =>
  useQuery({ queryKey: QUERY_KEYS.shiftContract(projectId, shiftId), queryFn: ({ signal }) => readShiftContract(projectId, shiftId, signal), enabled });

/** Every change of one item since its shift began. */
export const useItemChanges = (projectId: string, shiftId: string, itemId: string) =>
  useQuery({ queryKey: QUERY_KEYS.itemChanges(projectId, shiftId, itemId), queryFn: ({ signal }) => getJson<ItemChanges>(fillPath(SHIFT_PATHS.itemChanges, { projectId, shiftId, itemId }), signal) });

/** Who each agent the list of a shift names works as. */
export const useShiftAgents = (projectId: string, shiftId: string) =>
  useQuery({ queryKey: QUERY_KEYS.shiftAgents(projectId, shiftId), queryFn: ({ signal }) => getJson<PlanAgentsResponse>(fillPath(SHIFT_PATHS.agents, { projectId, shiftId }), signal) });

/** Makes one change to the list of a shift that runs or is paused, and answers with the shift. */
export const editShift = (projectId: string, shiftId: string, edit: ShiftEdit) => sendJson<ShiftDetail>(fillPath(SHIFT_PATHS.shiftEdit, { projectId, shiftId }), "POST", edit);

/** Moves an item of a shift to a draft or into a plan, and answers with the shift. */
export const sendShiftItem = (projectId: string, shiftId: string, request: ShiftItemToPlan) => sendJson<ShiftDetail>(fillPath(SHIFT_PATHS.shiftItemToPlan, { projectId, shiftId }), "POST", request);
