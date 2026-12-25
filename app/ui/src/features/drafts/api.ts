import type { Draft, DraftFields, DraftMove, DraftMoveResponse, DraftResponse, DraftsResponse, IssuesBroughtIn, IssuesResponse, OpenIssuesResponse } from "@contracts/drafts";
import { DRAFT_PATHS } from "@contracts/drafts";
import { QUERY_KEYS } from "@core/constants";
import { getJson, sendJson } from "@shared/api/client";
import { fillPath } from "@shared/api/paths";
import { type QueryClient, queryOptions, useQuery } from "@tanstack/react-query";

export const draftsQuery = (projectId: string) => queryOptions({ queryKey: QUERY_KEYS.drafts(projectId), queryFn: ({ signal }) => getJson<DraftsResponse>(fillPath(DRAFT_PATHS.drafts, { projectId }), signal) });

export const useDrafts = (projectId: string) => useQuery(draftsQuery(projectId));

/** Reads again what a change to a project's drafts shows in: its drafts, and the counts on the projects page. */
export const draftsChanged = (queryClient: QueryClient, projectId: string) =>
  Promise.all([QUERY_KEYS.drafts(projectId), QUERY_KEYS.projectsOverview].map((queryKey) => queryClient.invalidateQueries({ queryKey })));

/** Writes a draft, or changes the one `draftId` names. */
export const saveDraft = async (projectId: string, draftId: string | null, fields: DraftFields): Promise<Draft> => {
  const path = draftId === null ? fillPath(DRAFT_PATHS.drafts, { projectId }) : fillPath(DRAFT_PATHS.draft, { projectId, draftId });
  return (await sendJson<DraftResponse>(path, "POST", fields)).draft;
};

/** Moves a draft; null once it is closed, because it is with the shift it came from then. */
export const moveDraft = async (projectId: string, draftId: string, move: DraftMove, reason: string): Promise<Draft | null> =>
  (await sendJson<DraftMoveResponse>(fillPath(DRAFT_PATHS.move, { projectId, draftId }), "POST", { move, ...(reason === "" ? {} : { reason }) })).draft;

export const draftsToPlan = (projectId: string, drafts: readonly string[], plan: string) =>
  sendJson<DraftsResponse>(fillPath(DRAFT_PATHS.toPlan, { projectId }), "POST", { drafts, plan });

/** The project's open GitHub issues, to pick from. */
export const useOpenIssues = (projectId: string, wanted: boolean) =>
  useQuery({ queryKey: [...QUERY_KEYS.drafts(projectId), "issues"], queryFn: ({ signal }) => getJson<OpenIssuesResponse>(fillPath(DRAFT_PATHS.issues, { projectId }), signal), enabled: wanted, retry: false });

export const readIssues = (projectId: string, issues: readonly string[]) => sendJson<IssuesResponse>(fillPath(DRAFT_PATHS.issues, { projectId }), "POST", { issues });

export const bringIssuesIn = (projectId: string, issues: readonly string[]) => sendJson<IssuesBroughtIn>(fillPath(DRAFT_PATHS.bringIn, { projectId }), "POST", { issues });
