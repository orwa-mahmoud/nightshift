import { useTranslation } from "react-i18next";
import { errorCodeOf } from "../api/client";

/** What a field whose choices come from the server says while they are read, or once they could not be. */
export const useReading = (): ((query: { readonly isPending: boolean; readonly error: Error | null; readonly data: unknown }) => { readonly description?: string; readonly error?: string }) => {
  const { t } = useTranslation();
  return (query) => {
    if (query.data !== undefined) return {};
    return query.isPending ? { description: t("states.loading") } : { error: t(`errors.${errorCodeOf(query.error)}`) };
  };
};
