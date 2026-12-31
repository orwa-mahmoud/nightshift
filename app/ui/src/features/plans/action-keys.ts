import type { ItemList } from "@shared/items/ItemEditor";
import type { ListActions } from "@shared/plans/edited-list";

/** The catalog actions on waiting plans, as a click and a conversation name them. */
export const PLAN_ACTIONS = {
  create: "plan.create",
  read: "plan.read",
  add: "plan.add-item",
  change: "plan.change-item",
  move: "plan.move-item",
  remove: "plan.remove-item",
  gates: "plan.set-gates",
  section: "plan.set-section",
  opening: "plan.set-opening",
  moveSection: "plan.move-section",
  removeSection: "plan.remove-section",
  shift: "plan.set-shift",
  assign: "plan.assign",
  work: "plan.work",
  suggest: "plan.suggest",
  accept: "plan.accept-suggestions",
  ignore: "plan.ignore-suggestions",
  team: "plan.set-team",
  roles: "plan.set-roles",
  compete: "plan.set-competition",
  repositories: "plan.set-repositories",
  agent: "plan.set-agent",
  atOnce: "plan.set-builders-at-once",
  commits: "plan.set-commits",
  agents: "plan.agents",
  rename: "plan.rename",
  duplicate: "plan.duplicate",
  delete: "plan.delete",
  itemToPlan: "plan.item-to-plan",
} as const;

/** A waiting plan as the list its item form writes in. */
export const planList = (projectId: string, planKey: string): ItemList => ({ add: PLAN_ACTIONS.add, change: PLAN_ACTIONS.change, on: { projectId, planKey } });

/** The same, for what stands above its items. */
export const PLAN_LIST_ACTIONS: ListActions = { ...PLAN_ACTIONS, itemRoles: PLAN_ACTIONS.assign };
