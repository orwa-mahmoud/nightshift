import { ERROR_CODES } from "@contracts/api";
import { SHIFT_ERROR_CODES } from "@contracts/shifts";
import { useCallback } from "react";
import { useTranslation } from "react-i18next";
import { ApiError } from "./client";
import { reportError } from "./report-error";

/** Sends a failure to the log unless the server explained it: a refusal is the person's to read, anything else is a fault. */
export const reportUnexplained = (cause: unknown, place: string): void => {
  if (!(cause instanceof ApiError) || cause.code === ERROR_CODES.internal) reportError(cause, place);
};

/** Turns a failed call into words for the part of the screen that made it: the server's reason in the person's language, or the app's own fault. */
export const useFailureText = () => {
  const { t } = useTranslation();
  return useCallback((cause: unknown): string => {
    if (!(cause instanceof ApiError)) return t(`errors.${ERROR_CODES.internal}`);
    const code: string = cause.code;
    if (code === SHIFT_ERROR_CODES.fileOpen && cause.detail !== undefined) return t("fileOpenIn", { program: cause.detail });
    // A refusal by `ns` comes with its own reason, which says more than that it refused.
    return cause.code === ERROR_CODES.nsRefused && cause.detail !== undefined ? t("runRefused", { why: cause.detail }) : t(`errors.${cause.code}`);
  }, [t]);
};
