import { ApiError, errorCodeOf } from "@shared/api/client";
import { usePendingCall } from "@shared/hooks/use-pending-call";
import { useTranslation } from "react-i18next";

/** Runs one click's call and keeps its outcome: its failure in the person's words, with the app's own reason when it gave one. */
export const useCall = (place: string) => {
  const { t } = useTranslation();
  const call = usePendingCall(place);
  const reason = call.error instanceof ApiError ? call.error.detail : undefined;
  const words = call.error === null ? null : t(`errors.${errorCodeOf(call.error)}`);
  if (words === null) return { ...call, error: null };
  const said = reason === undefined ? words : `${words} ${reason}`;
  return { ...call, error: said };
};
