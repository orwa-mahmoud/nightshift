import { RECEIPT_STATUSES } from "@contracts/catalog";
import { useMutation } from "@tanstack/react-query";
import { useCallback } from "react";
import { useFailureText } from "../api/failure";
import { reportError } from "../api/report-error";
import { clickCall, useCatalog } from "./context";
import { useReceiptProblem } from "./receipt-problem";

type Arguments = Readonly<Record<string, unknown>>;

/**
 * Runs one catalog action from a click, the same action an agent calls, once for each set of arguments
 * in turn until one is refused: whether it is on its way, and why it did not go through in the person's
 * words. `onDone` runs with the last one's result once all did.
 */
export const useActionClicks = (key: string, onDone: (result: unknown) => void = () => undefined) => {
  const catalog = useCatalog();
  const problemOf = useReceiptProblem();
  const failureText = useFailureText();
  const sending = useMutation({
    mutationFn: async ([first, ...rest]: readonly [Arguments, ...Arguments[]]) => {
      let receipt = await catalog.execute(clickCall(key, first));
      for (const args of rest) {
        if (receipt.status !== RECEIPT_STATUSES.executed) break;
        receipt = await catalog.execute(clickCall(key, args));
      }
      return receipt;
    },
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

/** Runs one catalog action once from a click, as `useActionClicks` does. */
export const useActionClick = (key: string, onDone?: (result: unknown) => void) => {
  const { send: sendAll, sent, ...rest } = useActionClicks(key, onDone);
  const send = useCallback((args: Arguments, options?: Parameters<typeof sendAll>[1]) => { sendAll([args], options); }, [sendAll]);
  return { ...rest, send, sent: sent?.[0] };
};
