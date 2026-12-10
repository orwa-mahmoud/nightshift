import type { PlansResponse } from "@contracts/plans";
import { PLAN_PATHS } from "@contracts/plans";
import { QUERY_KEYS } from "@core/constants";
import { useQuery } from "@tanstack/react-query";
import { getJson } from "../api/client";
import { fillPath } from "../api/paths";

/** A project's waiting plans. */
export const usePlans = (projectId: string, enabled = true) =>
  useQuery({ queryKey: QUERY_KEYS.plans(projectId), queryFn: () => getJson<PlansResponse>(fillPath(PLAN_PATHS.plans, { projectId })), enabled });
