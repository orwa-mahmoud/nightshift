import type { LeftWorktree, LeftWorktreesResponse, WorktreeRemoval, WorktreeRemovalRequest } from "@contracts/health";
import { HEALTH_PATHS } from "@contracts/health";
import { QUERY_KEYS } from "@core/constants";
import { useQuery } from "@tanstack/react-query";
import { getJson, sendJson } from "../api/client";
import { fillPath } from "../api/paths";

/** The worktrees the project's shifts left. */
export const useLeftWorktrees = (projectId: string, enabled = true) =>
  useQuery({ queryKey: QUERY_KEYS.leftWorktrees(projectId), queryFn: ({ signal }) => getJson<LeftWorktreesResponse>(fillPath(HEALTH_PATHS.worktrees, { projectId }), signal), enabled });

export const removeWorktree = (projectId: string, request: WorktreeRemovalRequest) => sendJson<WorktreeRemoval>(fillPath(HEALTH_PATHS.worktrees, { projectId }), "POST", request);

/** The worktrees that go with a shift once it is archived: nothing keeps them. */
export const goesWithShift = ({ stays }: LeftWorktree): boolean => stays === null;

/** Whether the person can take it away: nothing keeps it, or what would be lost with it can be named. */
export const isRemovable = ({ stays, loss }: LeftWorktree): boolean => stays === null || loss !== null;
