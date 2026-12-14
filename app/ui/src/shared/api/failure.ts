import { useCallback } from "react";
import { useTranslation } from "react-i18next";
import { ApiError } from "./client";

/** Turns a failed call into words for the part of the screen that made it: the server's error code in the person's language. */
export const useFailureText = () => {
  const { t } = useTranslation();
  return useCallback((cause: unknown): string => (cause instanceof ApiError ? t(`errors.${cause.code}`) : String(cause)), [t]);
};
