import { ERROR_CODES, HTTP_STATUS } from "@contracts/api";
import { NAMESPACES } from "@core/constants";
import { ApiError } from "@shared/api/client";
import { reportError } from "@shared/api/report-error";
import { StateView } from "@shared/ui/StateView";
import { useCallback, useState } from "react";
import { useTranslation } from "react-i18next";

/**
 * Runs one of the council's calls for a click and keeps its outcome for the part of the screen
 * that made it: pending while it runs, and the reason it was refused afterwards.
 */
export const useCouncilCall = (place: string) => {
  const [pending, setPending] = useState(false);
  const [error, setError] = useState<unknown>(null);
  const run = useCallback(
    async (call: () => Promise<unknown>): Promise<boolean> => {
      setPending(true);
      setError(null);
      try {
        await call();
        return true;
      } catch (cause) {
        // A refusal the server explained is the owner's to read; anything else is also the log's.
        if (!(cause instanceof ApiError) || cause.code === ERROR_CODES.internal) reportError(cause, place);
        setError(cause);
        return false;
      } finally {
        setPending(false);
      }
    },
    [place],
  );
  return { run, pending, error, clear: () => { setError(null); } };
};

/** Why a council call did not go through: a round going on, the server's own reason for a refusal, or the app's words for the failure. */
export const CouncilProblem = ({ error }: Readonly<{ error: unknown }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { t: tCommon } = useTranslation();
  if (error === null || error === undefined) return null;
  const message = (() => {
    if (!(error instanceof ApiError)) return tCommon("errors.internal");
    if (error.status === HTTP_STATUS.conflict) return t("council.problems.busy");
    if (error.status === HTTP_STATUS.badRequest && error.detail !== undefined) return t("council.problems.refused", { detail: error.detail });
    return tCommon(`errors.${error.code}`);
  })();
  return <StateView state={{ kind: "failed", message }} />;
};
