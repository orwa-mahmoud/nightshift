import { PLAN_ACTIONS } from "../action-keys";
import { usePlanInHand } from "./context";

/** The item at a place of the plan in hand, with the action that writes its role lines; with none, the plan's own lines for every item. */
export const useRolesOf = (item: number | null) => {
  const { projectId, plan } = usePlanInHand();
  const ofItem = plan.items.find(({ number }) => number === item);
  const target = { projectId, planKey: plan.key, ...(ofItem === undefined ? {} : { item: ofItem.id ?? ofItem.number }) };
  return { ofItem, action: ofItem === undefined ? PLAN_ACTIONS.roles : PLAN_ACTIONS.assign, target };
};
