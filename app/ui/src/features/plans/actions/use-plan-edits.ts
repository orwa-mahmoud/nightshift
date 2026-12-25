import { NO_ARGUMENTS, type ActionKind } from "@contracts/catalog";
import type { Plan, PlanEdit } from "@contracts/plans";
import { QUERY_KEYS } from "@core/constants";
import { projectIdField, requiredTextArgument } from "@shared/catalog/arguments";
import { useAction } from "@shared/catalog/context";
import { useQueryClient } from "@tanstack/react-query";
import { noted, useSeatAsked } from "@shared/agents/use-seat-asked";
import { editPlan, readPlan } from "../api";
import { type Arguments, PLAN, type Placed } from "./plan-arguments";
import { changedIn, explained } from "./told";

/** Has a changed plan read again wherever it shows, the settings of its shift with it. */
export const usePlanChanged = () => {
  const client = useQueryClient();
  return (projectId: string) => Promise.all([QUERY_KEYS.plans(projectId), QUERY_KEYS.ruleSettingsOf(projectId)].map((queryKey) => client.invalidateQueries({ queryKey })));
};

/** Places the seats of one call, and keeps what to tell it of a model that its agent does not list. */
export const usePlacing = () => {
  const seatAsked = useSeatAsked("shift");
  const placing = () => {
    const notes: (string | null)[] = [];
    const placed: Placed = (named) => {
      const { seat, note } = seatAsked(named);
      notes.push(note);
      return seat;
    };
    return { placed, notes };
  };
  return { placing, seatAsked };
};

/** The plan as it stands, for an edit that needs what it says now. */
const planNow = (projectId: string, planKey: string) => async (): Promise<Plan> => (await readPlan(projectId, planKey)).plan;

/** An action that makes one edit to a plan its arguments name. */
export const usePlanEdit = (key: string, kind: ActionKind, description: string, properties: Readonly<Record<string, unknown>>, required: readonly string[], editOf: (args: Arguments, read: () => Promise<Plan>, placed: Placed) => PlanEdit | Promise<PlanEdit>): void => {
  const client = useQueryClient();
  const changed = usePlanChanged();
  const { placing, seatAsked } = usePlacing();
  useAction(
    () => ({
      descriptor: {
        key,
        kind,
        description,
        projectArgument: "projectId",
        arguments: NO_ARGUMENTS,
        jsonSchema: { type: "object", properties: { projectId: projectIdField(), planKey: PLAN, ...properties }, required: ["projectId", "planKey", ...required], additionalProperties: false },
      },
      run: async (args) => {
        const projectId = requiredTextArgument(args, "projectId");
        const planKey = requiredTextArgument(args, "planKey");
        const { placed, notes } = placing();
        try {
          const { plan, itemId } = await editPlan(projectId, planKey, await editOf(args, planNow(projectId, planKey), placed));
          return { ...changedIn(projectId, plan, itemId), ...noted(notes) };
        } catch (error) {
          throw explained(error);
        } finally {
          await changed(projectId);
        }
      },
    }),
    [client, seatAsked],
  );
};
