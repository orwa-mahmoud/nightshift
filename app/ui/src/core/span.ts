/**
 * The times inside a record's own words, such as `2026-10-22 01:31 → 03:40 (UTC+04:00), about 2 h`,
 * shown the way the reader's language writes them. Every word that is not a time stays as written.
 */
import { formatCalendarDate, formatDateRange, formatDateTime, parseRecordTime } from "./format";
import { DAY_MS } from "./time";

const DAY = String.raw`\d{4}-\d{2}-\d{2}`;
const CLOCK = String.raw`\d{2}:\d{2}(?::\d{2})?(?:Z|[+-]\d{2}:\d{2})?`;
const MOMENT = `${DAY}(?:[ T]${CLOCK})?`;
/** Two moments joined by an arrow, the second perhaps only a time of the first one's day, or any moment alone. */
const TIMES = new RegExp(String.raw`(?<![\w-])(${MOMENT})(?: → (${MOMENT}|${CLOCK}))?(?![\w:-])`, "g");
/** The zone a record names once, for every time in it that names none. */
const ZONE = / ?\(UTC([+-]\d{2}:\d{2})\)/g;
const HAS_ZONE = /(?:Z|[+-]\d{2}:\d{2})$/;
const ONLY_DAY = new RegExp(`^${DAY}$`);
const ONLY_CLOCK = new RegExp(`^${CLOCK}$`);
const DAY_LENGTH = "2026-12-16".length;

/** An instant a record names, or only a day. A time with no zone anywhere is told by the clock it was read from. */
type Moment = { readonly day: string } | { readonly at: Date; readonly zoned: boolean };

const read = (text: string, zone: string | null): Moment | null => {
  if (ONLY_DAY.test(text)) return { day: text };
  const written = text.replace(" ", "T");
  const own = HAS_ZONE.test(written.slice(DAY_LENGTH));
  const at = parseRecordTime(own ? written : `${written}${zone ?? "Z"}`);
  return Number.isNaN(at.getTime()) ? null : { at, zoned: own || zone !== null };
};

/** The clock a time with no zone is shown on: the one it was written from. */
const clockOf = (zoned: boolean): string | undefined => (zoned ? undefined : "UTC");

const show = (language: string, moment: Moment): string => ("day" in moment ? formatCalendarDate(language, moment.day) : formatDateTime(language, moment.at, clockOf(moment.zoned)));

/** A record's span, and any other time in its words, in the language; text that names no time stays as written. */
export const formatSpan = (language: string, value: string): string => {
  const zone = ZONE.exec(value)?.[1] ?? null;
  ZONE.lastIndex = 0;
  return value.replace(ZONE, "").replace(TIMES, (whole, startText: string, endText: string | undefined) => {
    const start = read(startText, zone);
    if (start === null) return whole;
    if (endText === undefined) return show(language, start);
    const sameDay = ONLY_CLOCK.test(endText);
    let end = read(sameDay ? `${startText.slice(0, DAY_LENGTH)} ${endText}` : endText, zone);
    if (end === null) return whole;
    // A time alone is on the day the span began, or the day after when the clock has gone round.
    if (sameDay && "at" in start && "at" in end && end.at < start.at) end = { ...end, at: new Date(end.at.getTime() + DAY_MS) };
    if ("at" in start && "at" in end && start.zoned === end.zoned && start.at <= end.at) return formatDateRange(language, start.at, end.at, clockOf(start.zoned));
    return `${show(language, start)} – ${show(language, end)}`;
  });
};
