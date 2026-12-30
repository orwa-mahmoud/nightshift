import { HEALTH_PATHS, RETENTION_QUERY, type Freed, type RetentionApplied, type RetentionApplyRequest, type RetentionCandidate, type RetentionPreview } from "@contracts/health";
import { QUERY_KEYS } from "@core/constants";
import { getJson, sendJson } from "@shared/api/client";
import { fillPath } from "@shared/api/paths";
import { freedBy } from "@shared/freed";
import { useQuery } from "@tanstack/react-query";

/** The absolute `path` as it is named from its shift's archive folder on. */
export const fromFolder = (folder: string, path: string): string => {
  const parts = path.split(/[\\/]/);
  const at = parts.indexOf(folder);
  return at >= 0 ? parts.slice(at).join("/") : path;
};

const queryOf = (kind: "condensed" | "logs", folder: string | null): string => {
  const params = new URLSearchParams();
  params.set(RETENTION_QUERY[kind], "1");
  if (folder !== null) params.set(RETENTION_QUERY.shift, folder);
  return params.toString();
};

const previewOf = (projectId: string, kind: "condensed" | "logs", folder: string | null, signal?: AbortSignal) =>
  getJson<RetentionPreview>(`${fillPath(HEALTH_PATHS.retention, { projectId })}?${queryOf(kind, folder)}`, signal);

/** Which summarized shifts' own records may go, each summary checked against them; read anew every time it is asked. Changes nothing. */
export const useOriginals = (projectId: string, enabled: boolean, folder: string | null = null) =>
  useQuery({
    queryKey: folder === null ? QUERY_KEYS.originals(projectId) : QUERY_KEYS.originalsOf(projectId, folder),
    queryFn: ({ signal }) => previewOf(projectId, "condensed", folder, signal),
    enabled,
    gcTime: 0,
  });

/** Which filed shifts' runtime logs may go; read anew every time it is asked. Changes nothing. */
export const useLogs = (projectId: string, enabled: boolean, folder: string | null = null) =>
  useQuery({
    queryKey: folder === null ? QUERY_KEYS.logs(projectId) : QUERY_KEYS.logsOf(projectId, folder),
    queryFn: ({ signal }) => previewOf(projectId, "logs", folder, signal),
    enabled,
    gcTime: 0,
  });

/** Deletes exactly the approved candidates, each checked again first; answers what went and what was left. */
export const applyRetention = (projectId: string, request: RetentionApplyRequest) =>
  sendJson<RetentionApplied>(fillPath(HEALTH_PATHS.retention, { projectId }), "POST", request);

/** What removing the preview's candidates of one archive folder gives back. */
export const freedByFolder = (candidates: readonly RetentionCandidate[], folder: string): Freed => freedBy(candidates.filter((one) => one.folder === folder));
