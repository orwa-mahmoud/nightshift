import { RECEIPT_STATUSES } from "@contracts/catalog";
import { ApiError } from "@shared/api/client";
import { clickCall, useCatalog } from "@shared/catalog/context";
import { useReceiptProblem } from "@shared/catalog/receipt-problem";
import { useState } from "react";
import { useTranslation } from "react-i18next";

/**
 * Runs an action from the person's own click, through the catalog an agent calls too. It answers
 * whether the action ran, keeps which one is running, and words why it did not.
 */
export const useClick = () => {
  const { t } = useTranslation();
  const catalog = useCatalog();
  const problemOf = useReceiptProblem();
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const click = (key: string, args: Readonly<Record<string, unknown>>): Promise<boolean> => {
    setError(null);
    setBusy(key);
    return catalog
      .execute(clickCall(key, args))
      .then(
        (receipt) => {
          if (receipt.status === RECEIPT_STATUSES.executed) return true;
          setError(problemOf(receipt));
          return false;
        },
        (cause: unknown) => {
          setError(cause instanceof ApiError ? t(`errors.${cause.code}`) : String(cause));
          return false;
        },
      )
      .finally(() => { setBusy(null); });
  };
  return { click, busy, error };
};
