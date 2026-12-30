import { ACTION_KINDS, NO_ARGUMENTS } from "@contracts/catalog";
import type { PlanManaged, PlanManageRequest } from "@contracts/plans";
import { QUERY_KEYS } from "@core/constants";
import { projectIdField, requiredTextArgument } from "@shared/catalog/arguments";
import { useAction } from "@shared/catalog/context";
import { NEW_PLAN_ARGUMENT, planMeant } from "@shared/plans/plan-argument";
import { projectTabPath } from "@shared/project-tabs";
import { ITEM, refOf } from "@shared/items/arguments";
import { useQueryClient } from "@tanstack/react-query";
import { useRef } from "react";
import { useLocation, useNavigate } from "react-router";
import { PLAN_ACTIONS } from "./action-keys";
import { managePlan } from "./api";
import { planPagePath } from "./paths";

const PROJECT = projectIdField();
const PLAN = { type: "string", description: "The plan's key, as its link and the look-ups give it." } as const;
const NAME = { type: "string", description: "Its name, which no other waiting plan has." } as const;

/** What a click and a conversation do with a whole waiting plan, on any page. A page open on the plan follows it. */
export const ManagePlanActions = () => {
  const queryClient = useQueryClient();
  const navigate = useNavigate();
  const { pathname } = useLocation();
  /** The page open now, which may be another one than when a change was sent. */
  const open = useRef(pathname);
  open.current = pathname;

  /** Sends the change, has the lists read again, and moves on from the plan's own page to where the change led. */
  const send = async (args: Readonly<Record<string, unknown>>, request: PlanManageRequest, follow: boolean): Promise<PlanManaged> => {
    const [projectId, planKey] = [requiredTextArgument(args, "projectId"), requiredTextArgument(args, "planKey")];
    const done = await managePlan(projectId, planKey, request);
    if (follow && open.current === planPagePath(projectId, planKey) && done.planKey !== planKey) {
      await navigate(done.planKey === null ? projectTabPath(projectId, "plans") : planPagePath(projectId, done.planKey), { replace: request.op !== "duplicate" });
    }
    // Every plan of the project, the open one too, is under the list's key.
    const stale = [QUERY_KEYS.plans(projectId), QUERY_KEYS.drafts(projectId), QUERY_KEYS.councils(projectId), QUERY_KEYS.schedules, QUERY_KEYS.projectsOverview];
    await Promise.all(stale.map((queryKey) => queryClient.invalidateQueries({ queryKey })));
    return done;
  };

  useAction(
    () => ({
      descriptor: {
        key: PLAN_ACTIONS.rename,
        kind: ACTION_KINDS.write,
        description: "Rename a waiting plan. Its record, its links and the project's schedules that start it stay with it.",
        projectArgument: "projectId",
        arguments: { type: "object", properties: { projectId: PROJECT, planKey: PLAN, name: NAME }, required: ["projectId", "planKey", "name"], additionalProperties: false },
      },
      run: (args) => send(args, { op: "rename", name: requiredTextArgument(args, "name") }, true),
    }),
    [pathname],
  );

  useAction(
    () => ({
      descriptor: {
        key: PLAN_ACTIONS.duplicate,
        kind: ACTION_KINDS.write,
        description: "Make a second waiting plan with the same contract, checks and items, under a name of its own.",
        projectArgument: "projectId",
        arguments: { type: "object", properties: { projectId: PROJECT, planKey: PLAN, name: NAME }, required: ["projectId", "planKey", "name"], additionalProperties: false },
      },
      run: (args) => send(args, { op: "duplicate", name: requiredTextArgument(args, "name") }, true),
    }),
    [pathname],
  );

  useAction(
    () => ({
      descriptor: {
        key: PLAN_ACTIONS.delete,
        kind: ACTION_KINDS.destructive,
        description: "Delete a waiting plan with its record and its discussion. keepItems first makes a draft of each open item. One that a schedule starts is refused.",
        projectArgument: "projectId",
        arguments: { type: "object", properties: { projectId: PROJECT, planKey: PLAN, keepItems: { type: "boolean", description: "Whether its open items are kept as drafts." } }, required: ["projectId", "planKey", "keepItems"], additionalProperties: false },
      },
      run: (args) => send(args, { op: "delete", keepItems: args.keepItems === true }, true),
    }),
    [pathname],
  );

  useAction(
    () => ({
      descriptor: {
        key: PLAN_ACTIONS.itemToPlan,
        kind: ACTION_KINDS.write,
        description: "Move an item of a waiting plan into another plan that waits, or copy it there; with newPlan, into a new plan.",
        projectArgument: "projectId",
        arguments: NO_ARGUMENTS,
        jsonSchema: {
          type: "object",
          properties: { projectId: PROJECT, planKey: PLAN, item: ITEM, to: { type: "string", description: "The other plan's name." }, newPlan: NEW_PLAN_ARGUMENT, copy: { type: "boolean", description: "Whether it stays in this plan too." } },
          required: ["projectId", "planKey", "item", "to"],
          additionalProperties: false,
        },
      },
      run: async (args) => {
        const to = await planMeant(queryClient, requiredTextArgument(args, "projectId"), requiredTextArgument(args, "to"), args.newPlan);
        return send(args, { op: "item", item: refOf(args.item), to, copy: args.copy === true }, false);
      },
    }),
    [pathname],
  );

  return null;
};
