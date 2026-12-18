import type { PlansResponse } from "@contracts/plans";
import { PLAN_PATHS } from "@contracts/plans";
import { QUERY_KEYS } from "@core/constants";
import { skipToken, useQuery } from "@tanstack/react-query";
import { getJson } from "../api/client";
import { fillPath } from "../api/paths";

/** A project's waiting plans; nothing is read while no project is named. */
export const usePlans = (projectId: string | null, enabled = true) =>
  useQuery({
    queryKey: QUERY_KEYS.plans(projectId ?? ""),
    queryFn: projectId === null ? skipToken : ({ signal }) => getJson<PlansResponse>(fillPath(PLAN_PATHS.plans, { projectId }), signal),
    enabled,
  });
