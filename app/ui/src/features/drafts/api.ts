import type { Draft, DraftFields, DraftMove, DraftResponse, DraftsResponse } from "@contracts/drafts";
import { DRAFT_PATHS } from "@contracts/drafts";
import { QUERY_KEYS } from "@core/constants";
import { getJson, sendJson } from "@shared/api/client";
import { fillPath } from "@shared/api/paths";
import { useQuery } from "@tanstack/react-query";

export const useDrafts = (projectId: string) =>
  useQuery({ queryKey: QUERY_KEYS.drafts(projectId), queryFn: ({ signal }) => getJson<DraftsResponse>(fillPath(DRAFT_PATHS.drafts, { projectId }), signal) });

/** Writes a draft, or changes the one `draftId` names. */
export const saveDraft = async (projectId: string, draftId: string | null, fields: DraftFields): Promise<Draft> => {
  const path = draftId === null ? fillPath(DRAFT_PATHS.drafts, { projectId }) : fillPath(DRAFT_PATHS.draft, { projectId, draftId });
  return (await sendJson<DraftResponse>(path, "POST", fields)).draft;
};

export const moveDraft = async (projectId: string, draftId: string, move: DraftMove, reason: string): Promise<Draft> =>
  (await sendJson<DraftResponse>(fillPath(DRAFT_PATHS.move, { projectId, draftId }), "POST", { move, ...(reason === "" ? {} : { reason }) })).draft;

export const draftsToPlan = (projectId: string, drafts: readonly string[], plan: string) =>
  sendJson<DraftsResponse>(fillPath(DRAFT_PATHS.toPlan, { projectId }), "POST", { drafts, plan });
