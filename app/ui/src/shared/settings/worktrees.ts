import type { WorktreeChange, WorktreeSettings } from "@contracts/plans";
import { ASK_OWNER_SHIFT, PLAN_PATHS } from "@contracts/plans";
import { QUERY_KEYS } from "@core/constants";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { getJson, sendJson } from "../api/client";
import { fillPath } from "../api/paths";

const worktreesPath = (projectId: string, shiftId: string | null): string => {
  const path = fillPath(PLAN_PATHS.worktrees, { projectId });
  return shiftId === null ? path : `${path}?${ASK_OWNER_SHIFT}=${encodeURIComponent(shiftId)}`;
};

/** What happens to merged Builder worktrees, for a project, or for one shift when `shiftId` names it. */
export const useWorktreeSettings = (projectId: string, shiftId: string | null) =>
  useQuery({
    queryKey: QUERY_KEYS.worktrees(projectId, shiftId),
    queryFn: ({ signal }) => getJson<WorktreeSettings>(worktreesPath(projectId, shiftId), signal),
  });

/** Changes it, for a project or for one shift. */
export const useSetWorktreeSettings = (projectId: string, shiftId: string | null) => {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (change: WorktreeChange) => sendJson<WorktreeSettings>(worktreesPath(projectId, shiftId), "POST", change),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: QUERY_KEYS.worktreesOf(projectId) }),
  });
};
