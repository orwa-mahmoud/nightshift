import { MINUTE_MS } from "./time";
/** Dates, numbers and durations in the active language, always with the digits 0–9. */
const LATIN_DIGITS = { numberingSystem: "latn" } as const;

export const formatNumber = (language: string, value: number, options: Intl.NumberFormatOptions = {}): string =>
  new Intl.NumberFormat(language, { ...options, ...LATIN_DIGITS }).format(value);

const RECORD_TIME = /^(\d{4}-\d{2}-\d{2}) (\d{2}:\d{2}(?::\d{2})?) \(UTC([+-]\d{2}:\d{2})\)$/;

/** A time as Nightshift records write it, `2026-12-01 22:10 (UTC+04:00)`, or any ISO time, as the instant it names. */
export const parseRecordTime = (value: string): Date => {
  const [, day, time, offset] = RECORD_TIME.exec(value.trim()) ?? [];
  return new Date(day === undefined || time === undefined || offset === undefined ? value : `${day}T${time}${offset}`);
};

export const formatDateTime = (language: string, value: Date | string): string =>
  new Intl.DateTimeFormat(language, { dateStyle: "medium", timeStyle: "short", ...LATIN_DIGITS }).format(typeof value === "string" ? parseRecordTime(value) : value);

/** A calendar date written as YYYY-MM-DD, such as Dec 11, 2026; it names a day, not an instant, so no time zone moves it. */
export const formatCalendarDate = (language: string, value: string): string =>
  new Intl.DateTimeFormat(language, { dateStyle: "medium", timeZone: "UTC", ...LATIN_DIGITS }).format(new Date(`${value}T00:00:00Z`));

/** A day as a heading reads it, such as Thursday, Dec 11, 2026. */
export const formatDay = (language: string, value: Date | string): string =>
  new Intl.DateTimeFormat(language, { weekday: "long", year: "numeric", month: "short", day: "numeric", ...LATIN_DIGITS }).format(typeof value === "string" ? parseRecordTime(value) : value);

/** The time of day alone, such as 8:00 PM. */
export const formatTime = (language: string, value: Date | string): string =>
  new Intl.DateTimeFormat(language, { timeStyle: "short", ...LATIN_DIGITS }).format(typeof value === "string" ? parseRecordTime(value) : value);

/** The local calendar day an instant falls on, as a key two instants of one day share. */
export const dayKey = (value: Date | string): string => {
  const date = typeof value === "string" ? parseRecordTime(value) : value;
  return `${String(date.getFullYear())}-${String(date.getMonth() + 1).padStart(2, "0")}-${String(date.getDate()).padStart(2, "0")}`;
};

const SPAN_ARROW = " → ";
const isTime = (text: string) => !Number.isNaN(parseRecordTime(text).getTime()) && /^\d{4}-\d{2}-\d{2}[T ]/.test(text);

/** From one instant to another, the day said once when both fall on it, as the language writes a range. */
export const formatDateRange = (language: string, start: Date | string, end: Date | string): string =>
  new Intl.DateTimeFormat(language, { dateStyle: "medium", timeStyle: "short", ...LATIN_DIGITS }).formatRange(
    typeof start === "string" ? parseRecordTime(start) : start,
    typeof end === "string" ? parseRecordTime(end) : end,
  );

/** The time a span ends at, and what its record says after it, such as `; 8h 43m working`. */
const SPAN_END = /^(\S+?)([;,]?(?:\s.*)?)$/;

/** A record's `start → end` span as a range in the language, with any words after it; any other text as written. */
export const formatSpan = (language: string, value: string): string => {
  const [start, rest, ...more] = value.split(SPAN_ARROW);
  const [, end, words = ""] = SPAN_END.exec(rest ?? "") ?? [];
  if (start === undefined || rest === undefined || more.length > 0) return value;
  if (isTime(start) && isTime(rest)) return formatDateRange(language, start, rest);
  return end !== undefined && isTime(start) && isTime(end) ? `${formatDateRange(language, start, end)}${words}` : value;
};

const HOUR_MINUTES = 60;

/** A duration as hours and minutes, in the language's own unit words. */
export const formatDuration = (language: string, milliseconds: number): string => {
  const totalMinutes = Math.round(milliseconds / MINUTE_MS);
  const hours = Math.floor(totalMinutes / HOUR_MINUTES);
  const minutes = totalMinutes % HOUR_MINUTES;
  const unit = (value: number, name: "hour" | "minute") =>
    formatNumber(language, value, { style: "unit", unit: name, unitDisplay: "short" });
  return hours > 0 ? `${unit(hours, "hour")} ${unit(minutes, "minute")}` : unit(minutes, "minute");
};

/** The bytes each unit a size is written in holds. */
export const BYTES_IN = { byte: 1, kilobyte: 1000, megabyte: 1000 ** 2, gigabyte: 1000 ** 3, terabyte: 1000 ** 4 } as const;

/** Those units, smallest first. */
const BYTE_UNITS = (Object.entries(BYTES_IN) as [keyof typeof BYTES_IN, number][]).map(([unit, bytes]) => ({ unit, bytes }));

/** A size in bytes in the largest unit it fills, such as 2.4 MB, in the language's own unit words. */
export const formatBytes = (language: string, bytes: number): string => {
  const fitting = BYTE_UNITS.findLast((entry) => entry.bytes <= Math.abs(bytes)) ?? { unit: "byte", bytes: BYTES_IN.byte };
  // A count of single bytes takes the unit's word, which the language puts in the plural; larger units keep their short symbol.
  const display = fitting.unit === "byte" ? "long" : "short";
  return formatNumber(language, bytes / fitting.bytes, { style: "unit", unit: fitting.unit, unitDisplay: display, maximumFractionDigits: 1 });
};
