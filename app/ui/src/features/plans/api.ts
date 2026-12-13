import type { ItemAssignment, PlanResponse, Seat, StartOptions, TemplatesResponse, WorkerRole, WorkersResponse } from "@contracts/plans";
import { PLAN_PATHS } from "@contracts/plans";
import { RUN_PATHS, type RunActionReceipt } from "@contracts/runs";
import { QUERY_KEYS } from "@core/constants";
import { getJson, sendJson } from "@shared/api/client";
import { fillPath } from "@shared/api/paths";
import { useQuery } from "@tanstack/react-query";

export const usePlan = (projectId: string, planKey: string) =>
  useQuery({ queryKey: QUERY_KEYS.plan(projectId, planKey), queryFn: () => getJson<PlanResponse>(fillPath(PLAN_PATHS.plan, { projectId, planKey })) });

export const useContractTemplates = (projectId: string) =>
  useQuery({ queryKey: QUERY_KEYS.contractTemplates(projectId), queryFn: () => getJson<TemplatesResponse>(fillPath(PLAN_PATHS.templates, { projectId })) });

export const useWorkers = (projectId: string) =>
  useQuery({ queryKey: QUERY_KEYS.workers(projectId), queryFn: () => getJson<WorkersResponse>(fillPath(PLAN_PATHS.workers, { projectId })) });

export const assignItem = (projectId: string, planKey: string, itemId: string, update: Partial<ItemAssignment>) =>
  sendJson<PlanResponse>(fillPath(PLAN_PATHS.assignment, { projectId, planKey, itemId }), "POST", update);

export const setRoleDefault = (projectId: string, role: WorkerRole, seat: Seat) =>
  sendJson<WorkersResponse>(fillPath(PLAN_PATHS.workers, { projectId }), "POST", { role, host: seat.host, model: seat.model ?? "", effort: seat.effort ?? "" });

/** What Start offers for the project: its branches, its member settings and the coordinator default. */
export const useStartOptions = (projectId: string, enabled: boolean) =>
  useQuery({ queryKey: QUERY_KEYS.startOptions(projectId), queryFn: () => getJson<StartOptions>(fillPath(PLAN_PATHS.startOptions, { projectId })), enabled });

export const readStartOptions = (projectId: string) => getJson<StartOptions>(fillPath(PLAN_PATHS.startOptions, { projectId }));

/** The choices a start is made with: who coordinates, and the branch and member settings when one is chosen. */
export interface StartChoices {
  readonly seat: Seat;
  readonly branch: string | null;
  readonly settings: string | null;
}

export const startPlan = (projectId: string, plan: string, choices: StartChoices) =>
  sendJson<RunActionReceipt>(fillPath(RUN_PATHS.runs, { projectId }), "POST", {
    plan,
    host: choices.seat.host,
    background: true,
    ...(choices.seat.model === undefined || choices.seat.model === "" ? {} : { model: choices.seat.model }),
    ...(choices.seat.effort === undefined || choices.seat.effort === "" ? {} : { effort: choices.seat.effort }),
    ...(choices.branch === null ? {} : { branch: choices.branch }),
    ...(choices.settings === null ? {} : { settings: choices.settings }),
  });

/** Gives every item of the plan that has none its id, as Start would, and answers the plan as it then stands. */
export const assignItemIds = (projectId: string, planKey: string) => sendJson<PlanResponse>(fillPath(PLAN_PATHS.itemIds, { projectId, planKey }), "POST", {});

/** A model picker's value (`host` or `host model <id>`) as a seat, and back. */
export const seatOfChoice = (value: string): Seat => {
  const [host = "", , ...model] = value.split(" ");
  return model.length === 0 ? { host } : { host, model: model.join(" ") };
};

export const choiceOfSeat = (seat: Seat | null | undefined): string | null => {
  if (seat === null || seat === undefined || seat.host === "") return null;
  return seat.model === undefined || seat.model === "" ? seat.host : `${seat.host} model ${seat.model}`;
};
