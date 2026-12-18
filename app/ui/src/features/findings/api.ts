import type { CloseFindingRequest, FindingDraftResponse, FindingsResponse } from "@contracts/findings";
import { FINDING_PATHS } from "@contracts/findings";
import { QUERY_KEYS } from "@core/constants";
import { getJson, sendJson } from "@shared/api/client";
import { fillPath } from "@shared/api/paths";
import { useQuery } from "@tanstack/react-query";

export const useFindings = (projectId: string) =>
  useQuery({ queryKey: QUERY_KEYS.findings(projectId), queryFn: ({ signal }) => getJson<FindingsResponse>(fillPath(FINDING_PATHS.findings, { projectId }), signal) });

export const closeFinding = (projectId: string, findingId: string, request: CloseFindingRequest) =>
  sendJson<FindingsResponse>(fillPath(FINDING_PATHS.close, { projectId, findingId }), "POST", request);

/** Keeps a finding for later as a draft; asked again, it answers with the same draft. */
export const keepFinding = (projectId: string, findingId: string) => sendJson<FindingDraftResponse>(fillPath(FINDING_PATHS.draft, { projectId, findingId }), "POST", {});
