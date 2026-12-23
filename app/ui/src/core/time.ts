/** Time units, so a duration reads by name rather than as a bare number. */
export const SECOND_MS = 1000;
export const MINUTE_S = 60;
export const MINUTE_MS = MINUTE_S * SECOND_MS;
export const HOUR_MS = 60 * MINUTE_MS;
export const DAY_MS = 24 * HOUR_MS;

/** An instant given in whole seconds since the epoch, as the ISO text the formatters read. */
export const isoOfEpoch = (seconds: number): string => new Date(seconds * SECOND_MS).toISOString();

/** Seconds as minutes and seconds on a clock face, such as 0:07 or 3:12. */
export const clockOf = (seconds: number): string => `${String(Math.floor(seconds / MINUTE_S))}:${String(seconds % MINUTE_S).padStart(2, "0")}`;
