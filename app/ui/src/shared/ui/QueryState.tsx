import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { ApiError } from "../api/client";
import { StateView } from "./StateView";

interface Props {
  readonly isPending: boolean;
  readonly error: Error | null;
  readonly onRetry: () => void;
  readonly skeleton?: ReactNode;
  readonly children: ReactNode;
}

const NO_ACCESS_STATUS = 401;

/** A query's loading, failure and content, each in the shared look. */
export const QueryState = ({ isPending, error, onRetry, skeleton, children }: Readonly<Props>) => {
  const { t } = useTranslation();
  if (isPending) return <StateView state={{ kind: "loading", skeleton }} />;
  if (error) {
    if (error instanceof ApiError && error.status === NO_ACCESS_STATUS) {
      return <StateView state={{ kind: "failed", message: t("errors.unauthorized") }} />;
    }
    const code = error instanceof ApiError ? error.code : "internal";
    return <StateView state={{ kind: "failed", message: t(`errors.${code}`), onRetry }} />;
  }
  return <>{children}</>;
};
