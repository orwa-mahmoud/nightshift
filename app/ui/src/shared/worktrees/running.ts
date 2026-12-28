import type { ProgramStop, ProgramStopped, RunningResponse } from "@contracts/health";
import { HEALTH_PATHS } from "@contracts/health";
import { QUERY_KEYS } from "@core/constants";
import { SECOND_MS } from "@core/time";
import { useQuery } from "@tanstack/react-query";
import { getJsonIfKnown, sendJson } from "../api/client";
import { fillPath } from "../api/paths";

/** How often a page that shows what runs looks again. */
const RUNNING_EVERY_MS = 15 * SECOND_MS;

/** The catalog action that shuts a program down. */
export const SHUT_DOWN_KEY = "program.shut-down";

/** What runs from the worktrees of the project's shifts, looked at again while it is shown; null from an older core, which has no such answer. */
export const useRunning = (projectId: string, enabled = true) =>
  useQuery({
    queryKey: QUERY_KEYS.running(projectId),
    queryFn: ({ signal }) => getJsonIfKnown<RunningResponse>(fillPath(HEALTH_PATHS.running, { projectId }), signal),
    enabled,
    refetchInterval: ({ state }) => (state.data === null ? false : RUNNING_EVERY_MS),
  });

export const shutDown = (projectId: string, request: ProgramStop) => sendJson<ProgramStopped>(fillPath(HEALTH_PATHS.running, { projectId }), "POST", request);
