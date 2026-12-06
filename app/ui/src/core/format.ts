/** Dates, numbers and durations in the active language, always with the digits 0–9. */
const LATIN_DIGITS = { numberingSystem: "latn" } as const;

export const formatNumber = (language: string, value: number, options: Intl.NumberFormatOptions = {}): string =>
  new Intl.NumberFormat(language, { ...options, ...LATIN_DIGITS }).format(value);

export const formatDateTime = (language: string, value: Date | string): string =>
  new Intl.DateTimeFormat(language, { dateStyle: "medium", timeStyle: "short", ...LATIN_DIGITS }).format(new Date(value));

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
