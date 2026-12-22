import { BYTES_IN } from "@core/format";

/** The unit the limit on an attachment is written in. */
export const MEGABYTE = BYTES_IN.megabyte;

export const bytesOf = (megabytes: number): number => Math.round(megabytes * MEGABYTE);

/** Whether a limit can be set: none at all, or one that lets at least a byte through. */
export const isLimit = (megabytes: number | null): megabytes is number | null => megabytes === null || bytesOf(megabytes) >= 1;
