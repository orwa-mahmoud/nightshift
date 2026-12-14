import { ERROR_CODES } from "@contracts/api";
import { RECEIPT_STATUSES } from "@contracts/catalog";
import { ApiError } from "@shared/api/client";
import { useFailureText } from "@shared/api/failure";
import { reportError } from "@shared/api/report-error";
import { useState } from "react";
import { clickCall, useCatalog } from "./context";
import { useReceiptProblem } from "./receipt-problem";

/**
 * Runs an action from the person's own click, through the catalog an agent calls too. It keeps which
 * action is running, whether the last one ran, and words why it did not. A failure the server did
 * not explain also goes to the log, under the action's key.
 */
export const useClick = () => {
  const catalog = useCatalog();
  const problemOf = useReceiptProblem();
  const failure = useFailureText();
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [done, setDone] = useState(false);
  /** Runs `key`, answering whether it ran. */
  const click = (key: string, args: Readonly<Record<string, unknown>>): Promise<boolean> => {
    setError(null);
    setDone(false);
    setBusy(key);
    return catalog
      .execute(clickCall(key, args))
      .then(
        (receipt) => {
          if (receipt.status === RECEIPT_STATUSES.executed) {
            setDone(true);
            return true;
          }
          setError(problemOf(receipt));
          return false;
        },
        (cause: unknown) => {
          if (!(cause instanceof ApiError) || cause.code === ERROR_CODES.internal) reportError(cause, key);
          setError(failure(cause));
          return false;
        },
      )
      .finally(() => { setBusy(null); });
  };
  /** Runs `key` and, once it ran, `after`. */
  const call = (key: string, args: Readonly<Record<string, unknown>>, after?: () => void) => {
    void click(key, args).then((ran) => { if (ran) after?.(); });
  };
  return { click, call, busy, error, done };
};
