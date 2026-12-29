import { seatFrom } from "@shared/agents/seat-from";
import { textArgument } from "@shared/catalog/arguments";
import type { AgentDefaultsResponse, HeldProfileChange, ItemAssignment, NewPlan, PlanAgentsResponse, PlanEdit, PlanEditResponse, PlanManaged, PlanManageRequest, PlanResponse, PlanWorkChange, PlanWorkResponse, Seat, SeatRole, StartOptions, TemplatesResponse } from "@contracts/plans";
import { type Seat as StartSeat, seatOf, seatText } from "@contracts/agents";
import { PLAN_AGENTS_QUERY, PLAN_PATHS } from "@contracts/plans";
import { SHIFT_PATHS, type BranchNameResponse, type ShiftActionReceipt, type StartShiftRequest } from "@contracts/shifts";
import { QUERY_KEYS } from "@core/constants";
import { getJson, sendJson } from "@shared/api/client";
import { fillPath } from "@shared/api/paths";
import { clickOf } from "@shared/delegation/api";
import { refreshSettings } from "@shared/settings/rules";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

export const usePlan = (projectId: string, planKey: string) =>
  useQuery({ queryKey: QUERY_KEYS.plan(projectId, planKey), queryFn: ({ signal }) => getJson<PlanResponse>(fillPath(PLAN_PATHS.plan, { projectId, planKey }), signal) });

export const useContractTemplates = (projectId: string) =>
  useQuery({ queryKey: QUERY_KEYS.contractTemplates(projectId), queryFn: ({ signal }) => getJson<TemplatesResponse>(fillPath(PLAN_PATHS.templates, { projectId }), signal) });

export const useWorkers = (projectId: string) =>
  useQuery({ queryKey: QUERY_KEYS.workers(projectId), queryFn: ({ signal }) => getJson<AgentDefaultsResponse>(fillPath(PLAN_PATHS.agentDefaults, { projectId }), signal) });

/** Renames, duplicates or deletes a plan, or moves or copies one of its items into another. */
export const managePlan = (projectId: string, planKey: string, request: PlanManageRequest) => sendJson<PlanManaged>(fillPath(PLAN_PATHS.manage, { projectId, planKey }), "POST", request);

/** Makes one edit to a waiting plan, from its page or a conversation. */
export const editPlan = (projectId: string, planKey: string, edit: PlanEdit) => sendJson<PlanEditResponse>(fillPath(PLAN_PATHS.planEdit, { projectId, planKey }), "POST", edit);

/** Who could work on what in a plan; it is read again whenever the plan is. */
export const usePlanWork = (projectId: string, planKey: string) =>
  useQuery({ queryKey: QUERY_KEYS.planWork(projectId, planKey), queryFn: ({ signal }) => getJson<PlanWorkResponse>(fillPath(PLAN_PATHS.planWork, { projectId, planKey }), signal) });

export const readPlanWork = (projectId: string, planKey: string) => getJson<PlanWorkResponse>(fillPath(PLAN_PATHS.planWork, { projectId, planKey }));

export const changePlanWork = (projectId: string, planKey: string, change: PlanWorkChange) => sendJson<PlanWorkResponse>(fillPath(PLAN_PATHS.planWork, { projectId, planKey }), "POST", change);

export const createPlan = (projectId: string, plan: NewPlan) => sendJson<PlanResponse>(fillPath(PLAN_PATHS.plans, { projectId }), "POST", plan);

export const readPlan = (projectId: string, planKey: string) => getJson<PlanResponse>(fillPath(PLAN_PATHS.plan, { projectId, planKey }));

export const assignItem = (projectId: string, planKey: string, itemId: string, update: Partial<ItemAssignment>) =>
  sendJson<PlanResponse>(fillPath(PLAN_PATHS.assignment, { projectId, planKey, itemId }), "POST", update);

export const setRoleDefault = (projectId: string, role: SeatRole, seat: Seat) =>
  sendJson<AgentDefaultsResponse>(fillPath(PLAN_PATHS.agentDefaults, { projectId }), "POST", { role, host: seat.host, connection: seat.connection ?? "", model: seat.model ?? "", effort: seat.effort ?? "" });

/** What Start offers for the plan: its branches, its member settings and the coordinator default. */
export const useStartOptions = (projectId: string, planKey: string, enabled: boolean) =>
  useQuery({ queryKey: QUERY_KEYS.startOptions(projectId, planKey), queryFn: ({ signal }) => getJson<StartOptions>(fillPath(PLAN_PATHS.startOptions, { projectId, planKey }), signal), enabled });

export const readStartOptions = (projectId: string, planKey: string) => getJson<StartOptions>(fillPath(PLAN_PATHS.startOptions, { projectId, planKey }));

/** What is wrong with `name` as the branch of a shift, asked of the project's own repository; nothing is asked for an empty name. */
export const useBranchProblem = (projectId: string, name: string | null) =>
  useQuery({
    queryKey: QUERY_KEYS.branchName(projectId, name ?? ""),
    queryFn: ({ signal }) => getJson<BranchNameResponse>(`${fillPath(SHIFT_PATHS.branchName, { projectId })}?name=${encodeURIComponent(name ?? "")}`, signal),
    enabled: name !== null && name !== "",
  });

/** The choices a start is made with: the seat that coordinates (its agent, and the connection, model and effort chosen with it), and the branch and member settings when one is chosen. */
interface StartChoices {
  readonly seat: StartSeat;
  /** The branch to work on, as written; null or empty leaves its name to the Coordinator. */
  readonly branch: string | null;
  /** How the Coordinator should name the branch, in the person's words. */
  readonly branchInstruction?: string;
  readonly settings: string | null;
  /** The person trusts the project's folder, for an agent that asks before it works in one. */
  readonly trustFolder?: boolean;
  /** The profile a plan without one takes; left out, none. */
  readonly profile?: string;
}

export const startPlan = (projectId: string, plan: string, choices: StartChoices, byPerson: boolean) =>
  sendJson<ShiftActionReceipt>(fillPath(SHIFT_PATHS.shifts, { projectId }), "POST", {
    plan,
    host: choices.seat.host,
    background: true,
    ...(choices.seat.connection === undefined || choices.seat.connection === "" ? {} : { connection: choices.seat.connection }),
    ...(choices.seat.model === undefined || choices.seat.model === "" ? {} : { model: choices.seat.model }),
    ...(choices.seat.effort === undefined || choices.seat.effort === "" ? {} : { effort: choices.seat.effort }),
    ...(choices.branch === null || choices.branch === "" ? {} : { branch: choices.branch }),
    ...(choices.branchInstruction === undefined || choices.branchInstruction === "" ? {} : { branchInstruction: choices.branchInstruction }),
    ...(choices.settings === null ? {} : { settings: choices.settings }),
    ...(choices.trustFolder === true ? { trustFolder: true } : {}),
    ...(choices.profile === undefined || choices.profile === "" ? {} : { profile: choices.profile }),
  } satisfies StartShiftRequest, undefined, clickOf(byPerson));

/** Gives every item of the plan that has none its id, as Start would, and answers the plan as it then stands. */
export const assignItemIds = (projectId: string, planKey: string) => sendJson<PlanResponse>(fillPath(PLAN_PATHS.itemIds, { projectId, planKey }), "POST", {});

/** A model picker's value as the seat a plan starts on; an empty host when the value names none. */
export const startSeatOfChoice = (value: string): StartSeat => seatOf(value) ?? { host: "" };

/** A model picker's value (`host` or `host/connection`, then `model <id>`) as a seat a plan records, and back. */
export const seatOfChoice = (value: string): Seat => startSeatOfChoice(value);

type SeatWords = { readonly [part in keyof StartSeat]?: string | undefined };

/** Whether two seats name the same agent, connection, model and effort. */
export const sameSeat = (left: SeatWords | null, right: SeatWords | null): boolean =>
  left?.host === right?.host && left?.connection === right?.connection && left?.model === right?.model && left?.effort === right?.effort;

/** The seat at another effort; null leaves it to the model. */
export const atEffort = ({ host, connection, model }: Seat, effort: string | null): Seat => seatFrom({ host, connection: connection ?? null, model: model ?? null, effort });

/** A seat with the effort a call gives beside it. */
export const withEffort = <T extends Seat>(seat: T, effort: unknown): T => (textArgument(effort) === "" ? seat : { ...seat, effort: textArgument(effort) });

export const choiceOfSeat = (seat: SeatWords | null | undefined): string | null => {
  if (seat?.host === undefined || seat.host === "") return null;
  return seatText({ host: seat.host, ...(seat.connection === undefined ? {} : { connection: seat.connection }), ...(seat.model === undefined ? {} : { model: seat.model }) });
};

const agentsPath = (projectId: string, planKey: string, asked: StartSeat | null): string => {
  const path = fillPath(PLAN_PATHS.planAgents, { projectId, planKey });
  if (asked === null) return path;
  const query = new URLSearchParams({ [PLAN_AGENTS_QUERY.host]: asked.host, ...(asked.connection === undefined ? {} : { [PLAN_AGENTS_QUERY.connection]: asked.connection }), ...(asked.model === undefined ? {} : { [PLAN_AGENTS_QUERY.model]: asked.model }), ...(asked.effort === undefined ? {} : { [PLAN_AGENTS_QUERY.effort]: asked.effort }) });
  return `${path}?${query.toString()}`;
};

/** Who each agent of a plan would work as once the start is asked to run on `asked`, and what stands in its way; read again whenever the plan is. */
export const usePlanAgents = (projectId: string, planKey: string, asked: StartSeat | null = null) =>
  useQuery({ queryKey: QUERY_KEYS.planAgents(projectId, planKey, asked === null ? "" : seatText(asked)), queryFn: ({ signal }) => getJson<PlanAgentsResponse>(agentsPath(projectId, planKey, asked), signal) });

export const readPlanAgents = (projectId: string, planKey: string) => getJson<PlanAgentsResponse>(fillPath(PLAN_PATHS.planAgents, { projectId, planKey }));

/** Changes what a waiting plan's own copy of its profile holds. Its settings follow the copy, so both are read again. */
export const useChangeHeldProfile = (projectId: string, planKey: string) => {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (change: HeldProfileChange) => sendJson(fillPath(PLAN_PATHS.planProfile, { projectId, planKey }), "POST", change),
    onSettled: () => refreshSettings(queryClient, projectId),
  });
};
