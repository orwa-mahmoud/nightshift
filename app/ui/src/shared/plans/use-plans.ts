import type { PlansResponse } from "@contracts/plans";
import { PLAN_PATHS } from "@contracts/plans";
import { QUERY_KEYS } from "@core/constants";
import { queryOptions, useQuery } from "@tanstack/react-query";
import { getJson } from "../api/client";
import { fillPath } from "../api/paths";
import { readAlike } from "./plan-name";

/** The read of a project's waiting plans. */
export const plansQuery = (projectId: string) => queryOptions({ queryKey: QUERY_KEYS.plans(projectId), queryFn: ({ signal }) => getJson<PlansResponse>(fillPath(PLAN_PATHS.plans, { projectId }), signal) });

/** A project's waiting plans; nothing is read while no project is named. */
export const usePlans = (projectId: string | null, enabled = true) => useQuery({ ...plansQuery(projectId ?? ""), enabled: enabled && projectId !== null });

/** Whether a plan of the project that waits has `name` already; `except` is the key of the plan the name is for. */
export const useNameTaken = (projectId: string, name: string, except?: string): boolean => (usePlans(projectId).data?.plans ?? []).some((plan) => plan.key !== except && readAlike(plan.name, name));
