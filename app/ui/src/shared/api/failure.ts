import { ERROR_CODES } from "@contracts/api";
import { SHIFT_ERROR_CODES } from "@contracts/shifts";
import { useCallback } from "react";
import { useTranslation } from "react-i18next";
import { ApiError, reasonWords } from "./client";
import { useReason } from "./reason";
import { reportError } from "./report-error";

/** Refusals that come with their own reason, which says more than that something was refused. */
export const EXPLAINED: ReadonlySet<string> = new Set([ERROR_CODES.nsRefused, SHIFT_ERROR_CODES.actionFailed]);

/** Sends a failure to the log unless the server explained it: a refusal is the person's to read, anything else is a fault. */
export const reportUnexplained = (cause: unknown, place: string): void => {
  if (!(cause instanceof ApiError) || cause.code === ERROR_CODES.internal) reportError(cause, place);
};

/** What a failure says of itself, in the words it came with: the server's reason, or the error's own message. */
export const saidBy = (cause: unknown): string => {
  if (cause instanceof ApiError) return cause.detail ?? cause.message;
  return cause instanceof Error ? cause.message : String(cause);
};

/** Turns a failed call into words for the part of the screen that made it: the server's reason in the person's language, or the app's own fault. */
export const useFailureText = () => {
  const { t } = useTranslation();
  const reason = useReason();
  return useCallback((cause: unknown): string => {
    if (!(cause instanceof ApiError)) return t(`errors.${ERROR_CODES.internal}`);
    const code: string = cause.code;
    if (code === SHIFT_ERROR_CODES.fileOpen && cause.detail !== undefined) return t("fileOpenIn", { program: cause.detail });
    if (code === SHIFT_ERROR_CODES.programStays && cause.detail !== undefined) return t("programStays", { program: cause.detail });
    if (EXPLAINED.has(code) && cause.detail !== undefined) return t("runRefused", { why: reason(cause.detail, reasonWords(cause)) });
    // A refusal the app has no words for is about what it sent.
    return t(`errors.${cause.code}`, { defaultValue: t(`errors.${ERROR_CODES.invalidRequest}`) });
  }, [t, reason]);
};
