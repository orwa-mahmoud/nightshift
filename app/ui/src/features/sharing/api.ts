import type { Cleaning, CleaningAnswer, PromoteAnswer, PromoteRequest, Room, SharingChange, SharingChangeAnswer } from "@contracts/sharing";
import { SHARING_PATHS } from "@contracts/sharing";
import { QUERY_KEYS } from "@core/constants";
import { getJson, sendJson } from "@shared/api/client";
import { fillPath } from "@shared/api/paths";
import { PERSON_CLICK } from "@shared/delegation/api";
import { useQuery } from "@tanstack/react-query";

/** A change of sharing: its preview, or with `apply` the managed ignore block rewritten. Nothing is staged either way. */
export const changeSharing = (projectId: string, change: SharingChange) =>
  sendJson<SharingChangeAnswer>(fillPath(SHARING_PATHS.change, { projectId }), "POST", change, undefined, change.apply || change.declineSigning === true ? PERSON_CLICK : {});

/** Writes the records chosen without what names the person's computer: the person's own click only. */
export const cleanRecords = (projectId: string, cleaning: Cleaning) => sendJson<CleaningAnswer>(fillPath(SHARING_PATHS.clean, { projectId }), "POST", cleaning, undefined, PERSON_CLICK);

/** Where the person's room is, and whether it keeps its own history. */
export const useRoom = (projectId: string) => useQuery({ queryKey: QUERY_KEYS.room(projectId), queryFn: ({ signal }) => getJson<Room>(fillPath(SHARING_PATHS.room, { projectId }), signal) });

/** Promoting a personal record into the shared tree: its preview, or with `apply` the copy, never staged. */
export const promoteRecord = (projectId: string, request: PromoteRequest) =>
  sendJson<PromoteAnswer>(fillPath(SHARING_PATHS.promote, { projectId }), "POST", request, undefined, request.apply ? PERSON_CLICK : {});

/** Makes the room its own Git repository, local only: the person's own click only. */
export const keepRoomHistory = (projectId: string) => sendJson<Room>(fillPath(SHARING_PATHS.roomHistory, { projectId }), "POST", {}, undefined, PERSON_CLICK);
