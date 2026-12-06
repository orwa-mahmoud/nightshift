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

const SPAN_ARROW = " → ";
const isTime = (text: string) => !Number.isNaN(parseRecordTime(text).getTime()) && /^\d{4}-\d{2}-\d{2}[T ]/.test(text);

/** A record's `start → end` span with each time in the language; any other text as written. */
export const formatSpan = (language: string, value: string): string => {
  const parts = value.split(SPAN_ARROW);
  return parts.length === 2 && parts.every(isTime) ? parts.map((part) => formatDateTime(language, part)).join(SPAN_ARROW) : value;
};

const MINUTE_MS = 60_000;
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
