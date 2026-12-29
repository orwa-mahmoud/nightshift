import { RECEIPT_STATUSES } from "@contracts/catalog";
import { useMutation } from "@tanstack/react-query";
import { useFailureText } from "../api/failure";
import { reportError } from "../api/report-error";
import { clickCall, useCatalog } from "./context";
import { useReceiptProblem } from "./receipt-problem";

/**
 * Runs one catalog action from a click, the same action an agent calls: whether it is on its way,
 * and why it did not go through in the person's words. `onDone` runs with its result once it did.
 */
export const useActionClick = (key: string, onDone: (result: unknown) => void = () => undefined) => {
  const catalog = useCatalog();
  const problemOf = useReceiptProblem();
  const failureText = useFailureText();
  const sending = useMutation({
    mutationFn: (args: Readonly<Record<string, unknown>>) => catalog.execute(clickCall(key, args)),
    onError: (error) => { reportError(error, key); },
    onSuccess: (receipt) => { if (receipt.status === RECEIPT_STATUSES.executed) onDone(receipt.result); },
  });
  const problem = (): string | null => {
    if (sending.error !== null) return failureText(sending.error);
    return sending.data !== undefined && sending.data.status !== RECEIPT_STATUSES.executed ? problemOf(sending.data) : null;
  };
  return {
    send: sending.mutate,
    pending: sending.isPending,
    sent: sending.variables,
    problem: problem(),
    /** Sent and not refused: what the page shows may hold it already, while its form still closes. */
    underway: sending.variables !== undefined && problem() === null,
  };
};
