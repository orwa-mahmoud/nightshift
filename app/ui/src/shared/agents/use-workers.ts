import type { AgentDefaultsResponse } from "@contracts/plans";
import { PLAN_PATHS } from "@contracts/plans";
import { QUERY_KEYS } from "@core/constants";
import { useQuery } from "@tanstack/react-query";
import { getJson } from "../api/client";
import { fillPath } from "../api/paths";

/** The agent each role takes in the project when nothing names one, and the agents the project added. */
export const useWorkers = (projectId: string) =>
  useQuery({ queryKey: QUERY_KEYS.workers(projectId), queryFn: ({ signal }) => getJson<AgentDefaultsResponse>(fillPath(PLAN_PATHS.agentDefaults, { projectId }), signal) });
