import type { Receipt } from "@contracts/catalog";
import { ERROR_CODES, type ErrorCode } from "@contracts/api";
import { RECEIPT_STATUSES } from "@contracts/catalog";
import { SHIFT_ERROR_CODES } from "@contracts/shifts";
import { useCallback } from "react";
import { useTranslation } from "react-i18next";
import { type ApiErrorCode, NETWORK_ERROR } from "../api/client";
import { EXPLAINED } from "../api/failure";
import { useReason } from "../api/reason";

// A shift action's refusals have their own words; a malformed run request is the app's own fault.
const WORDED_RUN_CODES = [SHIFT_ERROR_CODES.actionFailed, SHIFT_ERROR_CODES.folderUntrusted, SHIFT_ERROR_CODES.invalidBranch] as const;
const KNOWN_CODES = new Set<string>([...Object.values(ERROR_CODES), NETWORK_ERROR, ...WORDED_RUN_CODES]);

/** A code the app has words for. */
type WordedCode = ApiErrorCode | (typeof WORDED_RUN_CODES)[number];

const isKnownCode = (code: string | undefined): code is WordedCode => code !== undefined && KNOWN_CODES.has(code);

/** The error a click that did not go through is shown as: the server's own reason, else the app's fault, else a bad request. */
const problemCodeOf = (receipt: Receipt): WordedCode | ErrorCode => {
  if (isKnownCode(receipt.code)) return receipt.code;
  return receipt.status === RECEIPT_STATUSES.failed ? ERROR_CODES.internal : ERROR_CODES.invalidRequest;
};

/** Words for a click that did not go through, in the person's language; never a route or a status code. */
export const useReceiptProblem = (): ((receipt: Receipt) => string) => {
  const { t } = useTranslation();
  const reason = useReason();
  return useCallback((receipt) => (EXPLAINED.has(receipt.code ?? "") && receipt.said !== undefined ? t("runRefused", { why: reason(receipt.said, receipt.words) }) : t(`errors.${problemCodeOf(receipt)}`)), [t, reason]);
};
