import type { HealthWords } from "@contracts/health";
import { NAMESPACES } from "@core/constants";
import { worded } from "@shared/api/worded";
import { useTranslation } from "react-i18next";

/** Where the Health words keep why something of the history was kept or left. */
const REASONS = "retention.reason";

/** Says why something of the history was kept or left, in the reader's language, or in the core's `english` when the app has no words for it. */
export const useLeftReason = (): ((words: HealthWords, english: string) => string) => {
  const { i18n } = useTranslation(NAMESPACES.health);
  return (words, english) => worded({ i18n, ns: NAMESPACES.health, phrases: REASONS }, REASONS, words) ?? english;
};
