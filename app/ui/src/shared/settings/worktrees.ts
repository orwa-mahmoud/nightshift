import type { WorktreeChange, WorktreeSettings } from "@contracts/plans";
import { ASK_OWNER_RUN, PLAN_PATHS } from "@contracts/plans";
import { QUERY_KEYS } from "@core/constants";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { getJson, sendJson } from "../api/client";
import { fillPath } from "../api/paths";

const worktreesPath = (projectId: string, runId: string | null): string => {
  const path = fillPath(PLAN_PATHS.worktrees, { projectId });
  return runId === null ? path : `${path}?${ASK_OWNER_RUN}=${encodeURIComponent(runId)}`;
};

/** What happens to merged Builder worktrees, for a project, or for one shift when `runId` names it. */
export const useWorktreeSettings = (projectId: string, runId: string | null) =>
  useQuery({
    queryKey: QUERY_KEYS.worktrees(projectId, runId),
    queryFn: ({ signal }) => getJson<WorktreeSettings>(worktreesPath(projectId, runId), signal),
  });

/** Changes it, for a project or for one shift. */
export const useSetWorktreeSettings = (projectId: string, runId: string | null) => {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (change: WorktreeChange) => sendJson<WorktreeSettings>(worktreesPath(projectId, runId), "POST", change),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: QUERY_KEYS.worktreesOf(projectId) }),
  });
};
