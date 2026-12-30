/** Time units, so a duration reads by name rather than as a bare number. */
export const SECOND_MS = 1000;
export const MINUTE_S = 60;
export const MINUTE_MS = MINUTE_S * SECOND_MS;
export const HOUR_MS = 60 * MINUTE_MS;
export const DAY_MS = 24 * HOUR_MS;

/** An instant in milliseconds since the epoch, as the ISO text the formatters read. */
export const isoOf = (instant: number): string => new Date(instant).toISOString();

/** An instant given in whole seconds since the epoch, as the ISO text the formatters read. */
export const isoOfEpoch = (seconds: number): string => isoOf(seconds * SECOND_MS);

/** A part of a date or a time in the two digits a clock and a calendar give it. */
export const twoDigits = (value: number): string => String(value).padStart(2, "0");

/** The time of day `at` falls on by this computer's clock, as a time field spells it: `HH:MM`. */
export const clockTime = (at: Date): string => `${twoDigits(at.getHours())}:${twoDigits(at.getMinutes())}`;

/** Puts what happened first before what happened later. */
export const byTime = (left: Readonly<{ at: string }>, right: Readonly<{ at: string }>): number => Date.parse(left.at) - Date.parse(right.at);

/** Seconds as minutes and seconds on a clock face, such as 0:07 or 3:12. */
export const clockOf = (seconds: number): string => `${String(Math.floor(seconds / MINUTE_S))}:${twoDigits(seconds % MINUTE_S)}`;
