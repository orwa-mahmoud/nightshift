import type { HealthWords } from "@contracts/health";
import { NAMESPACES } from "@core/constants";
import { worded } from "@shared/api/worded";
import { useTranslation } from "react-i18next";

/** Where the Health words keep what the core says of the history: why something of it goes, stays or was left, and what is wrong with its rules. */
const REASONS = "retention.reason";

/** Words what the core says of the history in the reader's language; `null` when the app has no words for it. */
const useHistoryWords = (): ((words: HealthWords) => string | null) => {
  const { i18n } = useTranslation(NAMESPACES.health);
  return (words) => worded({ i18n, ns: NAMESPACES.health, phrases: REASONS }, REASONS, words);
};

/** Says why something of the history was kept or left, in the reader's language, or in the core's `english` when the app has no words for it. */
export const useLeftReason = (): ((words: HealthWords, english: string) => string) => {
  const say = useHistoryWords();
  return (words, english) => say(words) ?? english;
};

/** Says several sentences about something of the history, each a line in the reader's language, or the core's `english` as one line when the app has no words for one of them. */
export const useLeftReasons = (): ((words: readonly HealthWords[], english: string) => readonly string[]) => {
  const say = useHistoryWords();
  return (words, english) => {
    const lines = words.map(say).filter((line) => line !== null);
    return lines.length === words.length ? lines : [english];
  };
};
