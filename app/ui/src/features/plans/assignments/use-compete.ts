import type { CompetitionChange, PlanItem } from "@contracts/plans";
import { useActionClick } from "@shared/catalog/use-action-click";
import { PLAN_ACTIONS } from "../action-keys";
import { usePlanInHand } from "./context";

/** What a competition starts with. */
export const FIRST_CANDIDATES = 2;

/** Writes how an item is built: once, or as a competition and how that one goes. */
export const useCompete = (item: PlanItem) => {
  const { projectId, plan } = usePlanInHand();
  const saving = useActionClick(PLAN_ACTIONS.compete);
  const change = (next: CompetitionChange) => { saving.send({ projectId, planKey: plan.key, item: item.id ?? item.number, ...next }); };
  return { change, pending: saving.pending, problem: saving.problem };
};
