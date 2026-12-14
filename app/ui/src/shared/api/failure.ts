import { ERROR_CODES } from "@contracts/api";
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
  return useCallback((cause: unknown): string => t(`errors.${cause instanceof ApiError ? cause.code : ERROR_CODES.internal}`), [t]);
};
