import { RECEIPT_STATUSES } from "@contracts/catalog";
import { reportUnexplained, useFailureText } from "@shared/api/failure";
import { useState } from "react";
import { clickCall, useCatalog } from "./context";
import { useReceiptProblem } from "./receipt-problem";
import { useWhileShown } from "../hooks/use-while-shown";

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
  /** The server's code for what went wrong, when it gave one. */
  const [code, setCode] = useState<string | null>(null);
  const [done, setDone] = useState(false);
  /** What the last action answered, once it ran. */
  const [result, setResult] = useState<unknown>(undefined);
  /** Runs `key`, answering whether it ran. */
  const click = (key: string, args: Readonly<Record<string, unknown>>): Promise<boolean> => {
    setError(null);
    setCode(null);
    setDone(false);
    setResult(undefined);
    setBusy(key);
    return catalog
      .execute(clickCall(key, args))
      .then(
        (receipt) => {
          if (receipt.status === RECEIPT_STATUSES.executed) {
            setDone(true);
            setResult(receipt.result);
            return true;
          }
          setError(problemOf(receipt));
          setCode(receipt.code ?? null);
          return false;
        },
        (cause: unknown) => {
          reportUnexplained(cause, key);
          setError(failure(cause));
          return false;
        },
      )
      .finally(() => { setBusy(null); });
  };
  const andThen = useWhileShown((after: (() => void) | undefined) => { after?.(); });
  /** Runs `key` and, once it ran, `after`, while what was clicked is still shown. */
  const call = (key: string, args: Readonly<Record<string, unknown>>, after?: () => void) => {
    void click(key, args).then((ran) => { if (ran) andThen(after); });
  };
  return { click, call, busy, error, code, done, result };
};
