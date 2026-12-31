import type { ReceiptLink, ShiftDetail, ShiftItem } from "@contracts/shifts";
import { RECEIPT_KINDS } from "@contracts/shifts";
import { NAMESPACES } from "@core/constants";
import { useCallback } from "react";
import { useTranslation } from "react-i18next";

/** The pages the product itself keeps beside the receipts, each with a name of its own in the words files. */
const OWN_PAGES = ["architecture", "previous-report", "shift-map"] as const;

/** An item by its number and title, as its card and its receipt's both name it. */
export const numberedTitle = ({ number, title }: ShiftItem): string => `${String(number)}. ${title}`;

/** What a receipt is called in a list: its item's number and title, the morning report and the shift's own pages by their names, else its own name. */
export const useReceiptLabel = (): ((shift: ShiftDetail, receipt: ReceiptLink) => string) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  return useCallback(
    (shift, receipt) => {
      if (receipt.kind === RECEIPT_KINDS.morning) return t("receipt.morning");
      const item = shift.items.find((candidate) => candidate.id === receipt.itemId);
      if (item !== undefined) return numberedTitle(item);
      const own = OWN_PAGES.find((page) => page === receipt.id);
      return own === undefined ? receipt.id : t(`receipt.pages.${own}`);
    },
    [t],
  );
};
