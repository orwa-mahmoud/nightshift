import type { ListEditAction } from "@shared/plans/list-edits";
import { usePlanEdit } from "./use-plan-edits";

/** Offers an edit that every kind of list takes, on the waiting plan its arguments name. */
export const PlanEditAction = ({ edit }: Readonly<{ edit: ListEditAction }>) => {
  usePlanEdit(edit.key, edit.kind, edit.description, edit.properties, edit.required, edit.editOf);
  return null;
};
