import { MINUTE_MS, SECOND_MS, twoDigits } from "./time";
/** Dates, numbers and durations in the active language, always with the digits 0–9. */
const LATIN_DIGITS = { numberingSystem: "latn" } as const;

/** What the language writes between the thousands of a number, such as the comma in 12,000. */
export const thousandsMark = (language: string): string => new Intl.NumberFormat(language, LATIN_DIGITS).formatToParts(10_000).find((part) => part.type === "group")?.value ?? "";

/** The comma of each language that has its own; the others write a comma and a space. */
const LIST_COMMAS: Readonly<Record<string, string>> = { ar: "، ", ja: "、", zh: "、" };

/** What the language writes between two names of a list. */
export const listComma = (language: string): string => LIST_COMMAS[language] ?? ", ";

/** Names one after another with the language's own comma, and no "and" before the last. */
export const formatNames = (language: string, names: readonly (string | number)[]): string => names.join(listComma(language));

export const formatNumber = (language: string, value: number, options: Intl.NumberFormatOptions = {}): string =>
  new Intl.NumberFormat(language, { ...options, ...LATIN_DIGITS }).format(value);

const RECORD_TIME = /^(\d{4}-\d{2}-\d{2}) (\d{2}:\d{2}(?::\d{2})?) \(UTC([+-]\d{2}:\d{2})\)$/;

/** A time as Nightshift records write it, `2026-12-01 22:10 (UTC+04:00)`, or any ISO time, as the instant it names. */
export const parseRecordTime = (value: string): Date => {
  const [, day, time, offset] = RECORD_TIME.exec(value.trim()) ?? [];
  return new Date(day === undefined || time === undefined || offset === undefined ? value : `${day}T${time}${offset}`);
};

/** `at` as `format` writes it; `value` as it was written when it names no moment, such as a day a record puts in a thirteenth month. */
const written = (value: Date | string, at: Date, format: Intl.DateTimeFormat): string => (typeof value === "string" && Number.isNaN(at.getTime()) ? value : format.format(at));

const momentOf = (value: Date | string): Date => (typeof value === "string" ? parseRecordTime(value) : value);

/** A calendar date written as YYYY-MM-DD, such as Dec 11, 2026; it names a day, not an instant, so no time zone moves it. */
export const formatCalendarDate = (language: string, value: string): string =>
  written(value, new Date(`${value}T00:00:00Z`), new Intl.DateTimeFormat(language, { dateStyle: "medium", timeZone: "UTC", ...LATIN_DIGITS }));

const DATE_ALONE = /^\d{4}-\d{2}-\d{2}$/;

/** A day and time, on the reader's clock or on `timeZone`'s; the day alone when that is all that was recorded. */
export const formatDateTime = (language: string, value: Date | string, timeZone?: string): string => {
  if (typeof value === "string" && DATE_ALONE.test(value.trim())) return formatCalendarDate(language, value.trim());
  return written(value, momentOf(value), new Intl.DateTimeFormat(language, { dateStyle: "medium", timeStyle: "short", ...(timeZone === undefined ? {} : { timeZone }), ...LATIN_DIGITS }));
};

/** A day and time where there is little room: the year is said only when it is not the one of `now`. */
export const formatShortDateTime = (language: string, value: Date | string, now: Date = new Date()): string => {
  const at = momentOf(value);
  if (at.getFullYear() !== now.getFullYear()) return formatDateTime(language, value);
  return written(value, at, new Intl.DateTimeFormat(language, { month: "short", day: "numeric", hour: "numeric", minute: "2-digit", ...LATIN_DIGITS }));
};

/** A day as a heading reads it, such as Thursday, Dec 11, 2026. */
export const formatDay = (language: string, value: Date | string): string =>
  written(value, momentOf(value), new Intl.DateTimeFormat(language, { weekday: "long", year: "numeric", month: "short", day: "numeric", ...LATIN_DIGITS }));

/** The time of day alone, such as 8:00 PM. */
export const formatTime = (language: string, value: Date | string): string =>
  written(value, momentOf(value), new Intl.DateTimeFormat(language, { timeStyle: "short", ...LATIN_DIGITS }));

/** The local calendar day an instant falls on, as a key two instants of one day share. */
export const dayKey = (value: Date | string): string => {
  const date = momentOf(value);
  return `${String(date.getFullYear())}-${twoDigits(date.getMonth() + 1)}-${twoDigits(date.getDate())}`;
};

/** From one instant to another, the day said once when both fall on it, as the language writes a range. */
export const formatDateRange = (language: string, start: Date | string, end: Date | string, timeZone?: string): string =>
  new Intl.DateTimeFormat(language, { dateStyle: "medium", timeStyle: "short", ...(timeZone === undefined ? {} : { timeZone }), ...LATIN_DIGITS }).formatRange(
    momentOf(start),
    momentOf(end),
  );

const HOUR_MINUTES = 60;

/** A duration as hours and minutes, and as seconds within its first minute, in the language's own unit words, or its shortest signs for them. */
export const formatDuration = (language: string, milliseconds: number, unitDisplay: "short" | "narrow" = "short"): string => {
  const unit = (value: number, name: "hour" | "minute" | "second") =>
    formatNumber(language, value, { style: "unit", unit: name, unitDisplay });
  if (milliseconds > 0 && milliseconds < MINUTE_MS) return unit(Math.floor(milliseconds / SECOND_MS), "second");
  const totalMinutes = Math.round(milliseconds / MINUTE_MS);
  const hours = Math.floor(totalMinutes / HOUR_MINUTES);
  const minutes = totalMinutes % HOUR_MINUTES;
  return hours > 0 ? `${unit(hours, "hour")} ${unit(minutes, "minute")}` : unit(minutes, "minute");
};

/** A duration to the second, for one a person set: the seconds follow the minutes when there are any. */
export const formatExactDuration = (language: string, milliseconds: number): string => {
  const rest = milliseconds % MINUTE_MS;
  const parts = [milliseconds - rest, rest].filter((part) => part >= SECOND_MS);
  return parts.length === 0 ? formatDuration(language, 0) : parts.map((part) => formatDuration(language, part)).join(" ");
};

/** The bytes each unit a size is written in holds. */
export const BYTES_IN = { byte: 1, kilobyte: 1000, megabyte: 1000 ** 2, gigabyte: 1000 ** 3, terabyte: 1000 ** 4 } as const;

/** Those units, smallest first. */
const BYTE_UNITS = Object.keys(BYTES_IN) as (keyof typeof BYTES_IN)[];

/** How many of a unit make the next one: a thousand for what is stored, and 1024 for memory, as computers count their own. */
const UNIT_STEPS = { stored: BYTES_IN.kilobyte, memory: 1024 } as const;

/** How many bytes one `unit` of what is stored, or of memory, holds. */
export const bytesIn = (unit: keyof typeof BYTES_IN, of: keyof typeof UNIT_STEPS): number => UNIT_STEPS[of] ** BYTE_UNITS.indexOf(unit);

const formatSize = (language: string, bytes: number, step: number): string => {
  const power = Math.max(0, BYTE_UNITS.findLastIndex((_unit, index) => step ** index <= Math.abs(bytes)));
  const unit = BYTE_UNITS[power] ?? "byte";
  // A count of single bytes takes the unit's word, which the language puts in the plural; larger units keep their short symbol.
  const display = unit === "byte" ? "long" : "short";
  return formatNumber(language, bytes / step ** power, { style: "unit", unit, unitDisplay: display, maximumFractionDigits: 1 });
};

/** A size in bytes in the largest unit it fills, such as 2.4 MB, in the language's own unit words. */
export const formatBytes = (language: string, bytes: number): string => formatSize(language, bytes, UNIT_STEPS.stored);

/** An amount of memory in the largest unit it fills, so a computer sold with 16 GB reads as 16 GB. */
export const formatMemory = (language: string, bytes: number): string => formatSize(language, bytes, UNIT_STEPS.memory);
