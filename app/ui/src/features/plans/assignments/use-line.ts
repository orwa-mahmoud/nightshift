import type { Plan, ReviewAssignment } from "@contracts/plans";
import { clickCall, useCatalog } from "@shared/catalog/context";
import { useReceiptProblem } from "@shared/catalog/receipt-problem";
import { useFailureText } from "@shared/api/failure";
import { reportError } from "@shared/api/report-error";
import { RECEIPT_STATUSES } from "@contracts/catalog";
import { useMutation } from "@tanstack/react-query";
import { changeAt, type LineRef } from "./lines";

/** Writes one line of a plan as it is chosen, through the same action a conversation calls: whether it is on its way, and why it was not written. */
export const useLine = (projectId: string, plan: Plan) => {
  const catalog = useCatalog();
  const problemOf = useReceiptProblem();
  const failureText = useFailureText();
  const writing = useMutation({
    mutationFn: ({ ref, next }: { readonly ref: LineRef; readonly next: ReviewAssignment | null }) => {
      const { action, args } = changeAt(plan, ref, next);
      return catalog.execute(clickCall(action, { projectId, planKey: plan.key, ...args }));
    },
    onError: (error) => { reportError(error, "plan.line"); },
  });
  const { data, error } = writing;
  const refused = data !== undefined && data.status !== RECEIPT_STATUSES.executed ? problemOf(data) : null;
  return { write: (ref: LineRef, next: ReviewAssignment | null) => { writing.mutate({ ref, next }); }, pending: writing.isPending, problem: error === null ? refused : failureText(error) };
};
