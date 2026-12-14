import { HTTP_STATUS } from "@contracts/api";
import { NAMESPACES } from "@core/constants";
import { ApiError } from "@shared/api/client";
import { StateView } from "@shared/ui/StateView";
import { useTranslation } from "react-i18next";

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
