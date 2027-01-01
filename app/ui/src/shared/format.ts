import type { Freed } from "@contracts/health";
import { formatBytes, formatCalendarDate, formatDateRange, formatDateTime, formatDay, formatDuration, formatExactDuration, formatMemory, formatNames, formatNumber, formatShortDateTime, formatTime, listComma } from "@core/format";
import { formatSpan } from "@core/span";
import { useTranslation } from "react-i18next";
import { SECOND_MS, isoOfEpoch } from "@core/time";

/** Numbers, times and durations in the active language, digits 0–9. */
export const useFormat = () => {
  const { t, i18n } = useTranslation();
  const language = i18n.language;
  return {
    number: (value: number | null | undefined) => (value === null || value === undefined ? "—" : formatNumber(language, value)),
    /** A large count in a few characters, such as 12.2 M. */
    compact: (value: number | null | undefined) =>
      value === null || value === undefined ? "—" : formatNumber(language, value, { notation: "compact", maximumFractionDigits: 1 }),
    /** Several words as the language lists them, such as "Mon, Wed, and Fri". */
    list: (words: readonly string[]) => new Intl.ListFormat(language, { type: "conjunction" }).format(words),
    /** Several choices as the language lists them, such as "Claude, Codex, or Cursor". */
    either: (words: readonly string[]) => new Intl.ListFormat(language, { type: "disjunction" }).format(words),
    /** From one instant to another, both in whole seconds since the epoch. */
    epochRange: (start: number, end: number) => formatDateRange(language, isoOfEpoch(start), isoOfEpoch(end)),
    /** The comma between two names, for names that are links of their own. */
    comma: listComma(language),
    /** Names, files or numbers one after another, with the language's own comma. */
    names: (words: readonly (string | number)[]) => formatNames(language, words),
    /** A share such as 0.74 as 74%. */
    percent: (ratio: number) => formatNumber(language, ratio, { style: "percent", maximumFractionDigits: 0 }),
    /** So many of one unit of time in its full word, such as 30 minutes. */
    amount: (value: number, unit: "minute" | "hour" | "day") => formatNumber(language, value, { style: "unit", unit, unitDisplay: "long" }),
    /** A size in bytes in the largest unit it fills, such as 2.4 MB. */
    bytes: (value: number) => formatBytes(language, value),
    /** The room a removal gives back, such as 2.4 MB, or up to 2.4 MB where the disk cannot tell. */
    freed: ({ least, most }: Freed) => (least === most ? formatBytes(language, most) : t("upTo", { size: formatBytes(language, most) })),
    /** An amount of memory in bytes, such as 1.2 GB. */
    memory: (value: number) => formatMemory(language, value),
    duration: (seconds: number | null | undefined) => (seconds === null || seconds === undefined ? "—" : formatDuration(language, seconds * SECOND_MS)),
    /** A length of time a person set, to the second. */
    exactDuration: (seconds: number) => formatExactDuration(language, seconds * SECOND_MS),
    dateTime: (value: string | null | undefined) => (value === null || value === undefined || value === "" ? "—" : formatDateTime(language, value)),
    /** A day and time where there is little room, without the year while it is this one. */
    shortDateTime: (value: string) => formatShortDateTime(language, value),
    /** From one instant to another, the day said once when both fall on it. */
    range: (start: string, end: string) => formatDateRange(language, start, end),
    /** A calendar date written as YYYY-MM-DD. */
    calendarDate: (value: string) => formatCalendarDate(language, value),
    /** The day an instant falls on, as a heading. */
    day: (value: string) => formatDay(language, value),
    /** The time of day alone. */
    time: (value: string) => formatTime(language, value),
    /** A record's `start → end` span with each time in the active language; any other text as written. */
    span: (value: string | null | undefined) => (value === null || value === undefined || value === "" ? "—" : formatSpan(language, value)),
  };
};
