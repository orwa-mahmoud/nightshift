import type { Receipt } from "@contracts/catalog";
import { ERROR_CODES, type ErrorCode } from "@contracts/api";
import { RECEIPT_STATUSES } from "@contracts/catalog";
import { useTranslation } from "react-i18next";
import { type ApiErrorCode, NETWORK_ERROR } from "../api/client";

const KNOWN_CODES = new Set<string>([...Object.values(ERROR_CODES), NETWORK_ERROR]);

const isKnownCode = (code: string | undefined): code is ApiErrorCode => code !== undefined && KNOWN_CODES.has(code);

/** The error a click that did not go through is shown as: the server's own reason, else the app's fault, else a bad request. */
export const problemCodeOf = (receipt: Receipt): ApiErrorCode | ErrorCode => {
  if (isKnownCode(receipt.code)) return receipt.code;
  return receipt.status === RECEIPT_STATUSES.failed ? ERROR_CODES.internal : ERROR_CODES.invalidRequest;
};

/** Words for a click that did not go through, in the person's language; never a route or a status code. */
export const useReceiptProblem = (): ((receipt: Receipt) => string) => {
  const { t } = useTranslation();
  return (receipt) => t(`errors.${problemCodeOf(receipt)}`);
};
