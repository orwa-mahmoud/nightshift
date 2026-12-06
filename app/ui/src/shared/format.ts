import { formatDateTime, formatDuration, formatNumber, formatSpan } from "@core/format";
import { useTranslation } from "react-i18next";

/** Numbers, times and durations in the active language, digits 0–9. */
export const useFormat = () => {
  const { i18n } = useTranslation();
  const language = i18n.language;
  return {
    number: (value: number | null | undefined) => (value === null || value === undefined ? "—" : formatNumber(language, value)),
    duration: (seconds: number | null | undefined) => (seconds === null || seconds === undefined ? "—" : formatDuration(language, seconds * 1000)),
    dateTime: (value: string | null | undefined) => (value === null || value === undefined || value === "" ? "—" : formatDateTime(language, value)),
    /** A record's `start → end` span with each time in the active language; any other text as written. */
    span: (value: string | null | undefined) => (value === null || value === undefined || value === "" ? "—" : formatSpan(language, value)),
  };
};
