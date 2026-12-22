import { HTTP_STATUS } from "@contracts/api";
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { ApiError, errorCodeOf, NETWORK_ERROR } from "../api/client";
import { CONNECTION, useConnection } from "../api/connection";
import { CardsSkeleton } from "./CardsSkeleton";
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

/** The app did not answer, or does not know this browser: said once for the whole app, not by every part of a page. */
const isUnreached = (error: Error | null): boolean =>
  error instanceof ApiError && (error.code === NETWORK_ERROR || error.status === HTTP_STATUS.unauthorized);

/** Keep the last successful content mounted when a temporary refresh fails. */
export const QueryState = ({ isPending, error, hasData, onRetry, skeleton, failureMessage, children }: Readonly<Props>) => {
  const { t } = useTranslation();
  const connection = useConnection();
  if (connection !== CONNECTION.up && isUnreached(error)) return hasData ? children : (skeleton ?? <CardsSkeleton />);
  if (isPending && !hasData) return <StateView state={{ kind: "loading", skeleton }} />;
  if (error instanceof ApiError && error.status === HTTP_STATUS.unauthorized) {
    return <StateView state={{ kind: "failed", message: t("errors.unauthorized") }} />;
  }
  const code = errorCodeOf(error);
  const failure = error === null ? null : <StateView state={{ kind: "failed", message: failureMessage ?? t(`errors.${code}`), onRetry }} />;
  if (error !== null && (!hasData || !isTemporary(error))) return failure;
  return <>{failure}{children}</>;
};
