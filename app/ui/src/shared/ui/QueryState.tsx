import { ERROR_CODES, HTTP_STATUS } from "@contracts/api";
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { ApiError, NETWORK_ERROR } from "../api/client";
import { StateView } from "./StateView";

interface Props {
  readonly isPending: boolean;
  readonly error: Error | null;
  readonly hasData: boolean;
  readonly onRetry: () => void;
  readonly skeleton?: ReactNode;
  readonly failureMessage?: string;
  readonly children: ReactNode;
}

const isTemporary = (error: Error): boolean =>
  error instanceof ApiError && (error.code === NETWORK_ERROR || error.status >= HTTP_STATUS.internalError);

/** Keep the last successful content mounted when a temporary refresh fails. */
export const QueryState = ({ isPending, error, hasData, onRetry, skeleton, failureMessage, children }: Readonly<Props>) => {
  const { t } = useTranslation();
  if (isPending && !hasData) return <StateView state={{ kind: "loading", skeleton }} />;
  if (error instanceof ApiError && error.status === HTTP_STATUS.unauthorized) {
    return <StateView state={{ kind: "failed", message: t("errors.unauthorized") }} />;
  }
  const code = error instanceof ApiError ? error.code : ERROR_CODES.internal;
  const failure = error === null ? null : <StateView state={{ kind: "failed", message: failureMessage ?? t(`errors.${code}`), onRetry }} />;
  if (error !== null && (!hasData || !isTemporary(error))) return failure;
  return <>{failure}{children}</>;
};
