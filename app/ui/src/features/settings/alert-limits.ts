import { ALERT_KINDS, type AlertKind, type AlertLimits, MEMORY_ALERTS } from "@contracts/alerts";
import { bytesIn } from "@core/format";

/** The unit the limits of a kind are written in. */
const UNITS = { megabyte: "megabyte", gigabyte: "gigabyte" } as const;
type LimitUnit = (typeof UNITS)[keyof typeof UNITS];

const IN_MEGABYTES: ReadonlySet<AlertKind> = new Set([ALERT_KINDS.largeConversation, ALERT_KINDS.leftProcess]);

export const unitOf = (kind: AlertKind): LimitUnit => (IN_MEGABYTES.has(kind) ? UNITS.megabyte : UNITS.gigabyte);

/** How many bytes one unit of a limit of `kind` holds: memory is counted as computers count their own. */
export const unitBytes = (kind: AlertKind): number =>
  bytesIn(unitOf(kind), (MEMORY_ALERTS as readonly AlertKind[]).includes(kind) ? "memory" : "stored");

/** Whether what is free is told of when it falls, so that its warning is the lower limit. */
export const isFalling = (kind: AlertKind): boolean => kind === ALERT_KINDS.lowDisk;

/** Whether `limits` can stand: above 0, and the notice first. */
export const canStand = (kind: AlertKind, { notice, warning }: AlertLimits): boolean =>
  notice >= 1 && warning >= 1 && (isFalling(kind) ? notice >= warning : notice <= warning);
