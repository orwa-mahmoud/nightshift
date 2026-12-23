import type { Choice } from "@shared/ui/choices";

/** The zone every list of zones leaves to be known by its short name. */
const UTC = "UTC";

/** A zone as a person reads it: `America/New_York` is "America/New York". */
export const zoneName = (zone: string): string => zone.replaceAll("_", " ");

/** Every time zone a schedule can keep. */
export const ZONES: readonly Choice[] = [...new Set([UTC, ...Intl.supportedValuesOf("timeZone")])].map((zone) => ({ value: zone, label: zoneName(zone) }));

/** The zone the computer that shows the form is set to. */
export const ownZone = (): string => Intl.DateTimeFormat().resolvedOptions().timeZone;

/** Whether `zone` names a time zone, also by an older name that no list offers. */
export const isZone = (zone: string): boolean => {
  try {
    return new Intl.DateTimeFormat("en", { timeZone: zone }).resolvedOptions().timeZone !== "";
  } catch (cause) {
    if (cause instanceof RangeError) return false;
    throw cause;
  }
};

/** The clock in `zone` now, as `YYYY-MM-DD HH:MM`; an empty zone is the computer's own. */
export const clockIn = (zone: string): string =>
  // Swedish writes a date and a time in this order, with these marks.
  new Intl.DateTimeFormat("sv-SE", { dateStyle: "short", timeStyle: "short", timeZone: zone === "" || !isZone(zone) ? ownZone() : zone }).format(new Date());
