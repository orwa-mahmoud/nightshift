import type { Receipt } from "@contracts/catalog";
import { ERROR_CODES, type ErrorCode } from "@contracts/api";
import { RECEIPT_STATUSES } from "@contracts/catalog";
import { SHIFT_ERROR_CODES } from "@contracts/shifts";
import { useTranslation } from "react-i18next";
import { type ApiErrorCode, NETWORK_ERROR } from "../api/client";

// A shift action's refusals have their own words; a malformed run request is the app's own fault.
const WORDED_RUN_CODES = [SHIFT_ERROR_CODES.actionFailed, SHIFT_ERROR_CODES.planRoomOpen, SHIFT_ERROR_CODES.folderUntrusted, SHIFT_ERROR_CODES.invalidBranch] as const;
/** Refusals by `ns`, which come with its own reason. */
const EXPLAINED = new Set<string>([SHIFT_ERROR_CODES.actionFailed, ERROR_CODES.nsRefused]);
const KNOWN_CODES = new Set<string>([...Object.values(ERROR_CODES), NETWORK_ERROR, ...WORDED_RUN_CODES]);

/** A code the app has words for. */
type WordedCode = ApiErrorCode | (typeof WORDED_RUN_CODES)[number];

const isKnownCode = (code: string | undefined): code is WordedCode => code !== undefined && KNOWN_CODES.has(code);

/** The error a click that did not go through is shown as: the server's own reason, else the app's fault, else a bad request. */
export const problemCodeOf = (receipt: Receipt): WordedCode | ErrorCode => {
  if (isKnownCode(receipt.code)) return receipt.code;
  return receipt.status === RECEIPT_STATUSES.failed ? ERROR_CODES.internal : ERROR_CODES.invalidRequest;
};

/** Words for a click that did not go through, in the person's language; never a route or a status code. */
export const useReceiptProblem = (): ((receipt: Receipt) => string) => {
  const { t } = useTranslation();
  return (receipt) => (EXPLAINED.has(receipt.code ?? "") && receipt.said !== undefined ? t("runRefused", { why: receipt.said }) : t(`errors.${problemCodeOf(receipt)}`));
};
