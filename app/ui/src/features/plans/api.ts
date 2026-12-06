import type { AssignmentResponse, ItemAssignment, PlanResponse, PlansResponse, Seat, TemplatesResponse, WorkerRole, WorkersResponse } from "@contracts/plans";
import { PLAN_PATHS } from "@contracts/plans";
import { RUN_PATHS, type RunActionReceipt } from "@contracts/runs";
import { QUERY_KEYS } from "@core/constants";
import { getJson, sendJson } from "@shared/api/client";
import { fillPath } from "@shared/api/paths";
import { useQuery } from "@tanstack/react-query";

export const usePlans = (projectId: string) =>
  useQuery({ queryKey: QUERY_KEYS.plans(projectId), queryFn: () => getJson<PlansResponse>(fillPath(PLAN_PATHS.plans, { projectId })) });

export const usePlan = (projectId: string, planKey: string) =>
  useQuery({ queryKey: QUERY_KEYS.plan(projectId, planKey), queryFn: () => getJson<PlanResponse>(fillPath(PLAN_PATHS.plan, { projectId, planKey })) });

export const useContractTemplates = (projectId: string) =>
  useQuery({ queryKey: QUERY_KEYS.contractTemplates(projectId), queryFn: () => getJson<TemplatesResponse>(fillPath(PLAN_PATHS.templates, { projectId })) });

export const useWorkers = (projectId: string) =>
  useQuery({ queryKey: QUERY_KEYS.workers(projectId), queryFn: () => getJson<WorkersResponse>(fillPath(PLAN_PATHS.workers, { projectId })) });

export const assignItem = (projectId: string, planKey: string, itemId: string, update: Partial<ItemAssignment>) =>
  sendJson<AssignmentResponse>(fillPath(PLAN_PATHS.assignment, { projectId, planKey, itemId }), "POST", update);

export const setRoleDefault = (projectId: string, role: WorkerRole, seat: Seat) =>
  sendJson<WorkersResponse>(fillPath(PLAN_PATHS.workers, { projectId }), "POST", { role, host: seat.host, model: seat.model ?? "", effort: seat.effort ?? "" });

export const startPlan = (projectId: string, plan: string, seat: Seat) =>
  sendJson<RunActionReceipt>(fillPath(RUN_PATHS.runs, { projectId }), "POST", { plan, host: seat.host, background: true, ...(seat.model === undefined ? {} : { model: seat.model }) });

/** A model picker's value (`host` or `host model <id>`) as a seat, and back. */
export const seatOfChoice = (value: string): Seat => {
  const [host = "", , ...model] = value.split(" ");
  return model.length === 0 ? { host } : { host, model: model.join(" ") };
};

export const choiceOfSeat = (seat: Seat | null | undefined): string | null =>
  seat === null || seat === undefined || seat.host === "" ? null : seat.model === undefined || seat.model === "" ? seat.host : `${seat.host} model ${seat.model}`;
