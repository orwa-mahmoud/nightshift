import type { HealthWords } from "@contracts/health";
import { NAMESPACES } from "@core/constants";
import { useCallback } from "react";
import { useTranslation } from "react-i18next";
import { worded } from "./worded";

/** Where the shared words keep the core's reasons for what it did not do. */
const REASONS = "reason";

/** Says why the core did not do something, in the reader's language, or in the core's `english` when it sent no words or the app has none for them. */
export const useReason = (): ((english: string, words?: HealthWords) => string) => {
  const { i18n } = useTranslation(NAMESPACES.common);
  return useCallback((english, words) => (words === undefined ? null : worded({ i18n, ns: NAMESPACES.common, phrases: REASONS }, REASONS, words)) ?? english, [i18n]);
};
