import type { Plan } from "@contracts/plans";
import type { EditedList } from "@shared/plans/edited-list";
import { type ListInHand, ListInHandProvider } from "@shared/team/context";
import { createContext, type ReactNode, useContext, useMemo } from "react";
import { PLAN_LIST_ACTIONS } from "../action-keys";

/** The waiting plan a screen shows and changes, with its agents and what each role can be given. */
interface PlanInHand extends Omit<ListInHand, "list" | "plan"> {
  readonly plan: Plan;
}

const Context = createContext<PlanInHand | null>(null);

/** A waiting plan as the list its contract, its gates and its agents are changed on. */
export const planEdited = (projectId: string, planKey: string): EditedList => ({ on: { projectId, planKey }, actions: PLAN_LIST_ACTIONS });

/** Gives a screen the plan it shows, and the shared fields of its agents the list they write on. */
export const PlanInHandProvider = ({ value, children }: Readonly<{ value: PlanInHand | null; children: ReactNode }>) => {
  const list = useMemo(() => (value === null ? null : { ...value, list: planEdited(value.projectId, value.plan.key) }), [value]);
  return (
    <Context.Provider value={value}>
      <ListInHandProvider value={list}>{children}</ListInHandProvider>
    </Context.Provider>
  );
};

export const usePlanInHand = (): PlanInHand => {
  const plan = useContext(Context);
  if (plan === null) throw new Error("a plan's agents are shown inside PlanInHandProvider");
  return plan;
};
