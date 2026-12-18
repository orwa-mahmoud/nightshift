import type { RetentionApplied, RetentionApplyRequest, RetentionExportRequest, RetentionExported, RetentionPreview, RetentionRestoreRequest, RetentionRestored } from "@contracts/health";
import { HEALTH_PATHS } from "@contracts/health";
import { QUERY_KEYS } from "@core/constants";
import { getJson, sendJson } from "@shared/api/client";
import { fillPath } from "@shared/api/paths";
import { useQuery } from "@tanstack/react-query";

/** Where the project's retention preview is kept in the query cache. */
export const retentionKey = (projectId: string) => [...QUERY_KEYS.projectHealth(projectId), "retention"] as const;

/** What `ns retain-history` would expire, keep and protect, with storage by category. A preview changes nothing. */
export const previewRetention = (projectId: string) => getJson<RetentionPreview>(fillPath(HEALTH_PATHS.retention, { projectId }));

export const useRetentionPreview = (projectId: string) => useQuery({ queryKey: retentionKey(projectId), queryFn: () => previewRetention(projectId) });

/** Removes exactly the approved candidates of a preview, each rechecked under the site lock; answers what it removed and skipped. */
export const applyRetention = (projectId: string, request: RetentionApplyRequest) => sendJson<RetentionApplied>(fillPath(HEALTH_PATHS.retention, { projectId }), "POST", request);

/** Writes the candidates to a verified compressed archive with a manifest of digests. */
export const exportRetention = (projectId: string, request: RetentionExportRequest) => sendJson<RetentionExported>(fillPath(HEALTH_PATHS.retentionExport, { projectId }), "POST", request);

/** Puts an exported archive back, verified against its manifest. */
export const restoreRetention = (projectId: string, request: RetentionRestoreRequest) => sendJson<RetentionRestored>(fillPath(HEALTH_PATHS.retentionRestore, { projectId }), "POST", request);
