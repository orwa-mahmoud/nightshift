import type { Schedule } from "./schedule.js";

const MINUTE_MS = 60_000;
const HOUR_MS = 60 * MINUTE_MS;
const DAY_MS = 24 * HOUR_MS;
const WEEKDAYS = ["sun", "mon", "tue", "wed", "thu", "fri", "sat"] as const;
/** How far ahead to look for the next due time before deciding there is none. */
const SEARCH_DAYS = 400;

interface WallClock {
  readonly year: number;
  readonly month: number;
  readonly day: number;
  readonly hour: number;
  readonly minute: number;
  readonly weekday: number;
}

/** The wall clock in a zone at an instant. */
export const wallClockAt = (instant: Date, zone: string): WallClock => {
  const parts = new Intl.DateTimeFormat("en-US", {
    timeZone: zone,
    year: "numeric",
    month: "numeric",
    day: "numeric",
    hour: "numeric",
    minute: "numeric",
    weekday: "short",
    hourCycle: "h23",
  }).formatToParts(instant);
  const part = (type: Intl.DateTimeFormatPartTypes) => parts.find((item) => item.type === type)?.value ?? "";
  return {
    year: Number(part("year")),
    month: Number(part("month")),
    day: Number(part("day")),
    hour: Number(part("hour")),
    minute: Number(part("minute")),
    weekday: WEEKDAYS.indexOf(part("weekday").toLowerCase().slice(0, 3) as (typeof WEEKDAYS)[number]),
  };
};

const offsetAt = (instant: Date, zone: string): number => {
  const wall = wallClockAt(instant, zone);
  const asUtc = Date.UTC(wall.year, wall.month - 1, wall.day, wall.hour, wall.minute);
  return asUtc - Math.floor(instant.getTime() / MINUTE_MS) * MINUTE_MS;
};

/**
 * The instant a wall-clock time happens in a zone. A time the clocks skip (the hour lost when
 * summer time starts) happens at the first minute after the gap.
 */
export const instantOf = (year: number, month: number, day: number, hour: number, minute: number, zone: string): Date => {
  const naive = Date.UTC(year, month - 1, day, hour, minute);
  let guess = naive - offsetAt(new Date(naive), zone);
  guess = naive - offsetAt(new Date(guess), zone);
  const wall = wallClockAt(new Date(guess), zone);
  if (wall.hour === hour && wall.minute === minute && wall.day === day) return new Date(guess);
  // In a gap the wall clock never shows that time; the minute after the jump is the nearest real one.
  return new Date(guess + (offsetAt(new Date(guess + HOUR_MS), zone) - offsetAt(new Date(guess), zone)));
};

const daysInMonth = (year: number, month: number): number => new Date(Date.UTC(year, month, 0)).getUTCDate();

const [hourOf, minuteOf] = [(time: string) => Number(time.slice(0, 2)), (time: string) => Number(time.slice(3, 5))];

/** The zone a schedule's times are in: its own, else the computer's. */
export const zoneOf = (schedule: Schedule, systemZone: string): string => schedule.timezone ?? systemZone;

/**
 * The first time after `after` the schedule is due, or null when it never is again. A monthly
 * schedule on a day a month lacks runs on that month's last day. Interval schedules count from
 * when they were made.
 */
export const nextDue = (schedule: Schedule, after: Date, systemZone: string): Date | null => {
  const zone = zoneOf(schedule, systemZone);
  const afterMs = after.getTime();

  if (schedule.cadence === "minutes" || schedule.cadence === "hours") {
    const step = (schedule.every ?? 1) * (schedule.cadence === "minutes" ? MINUTE_MS : HOUR_MS);
    const start = schedule.createdAt.getTime();
    const steps = Math.max(1, Math.floor((afterMs - start) / step) + 1);
    return new Date(start + steps * step);
  }

  const time = schedule.time ?? "00:00";
  if (schedule.cadence === "once") {
    if (schedule.date === null) return null;
    const [year, month, day] = schedule.date.split("-").map(Number);
    const due = instantOf(year ?? 0, month ?? 0, day ?? 0, hourOf(time), minuteOf(time), zone);
    return due.getTime() > afterMs ? due : null;
  }

  const startWall = wallClockAt(after, zone);
  for (let offset = 0; offset <= SEARCH_DAYS; offset += 1) {
    const dayStart = new Date(Date.UTC(startWall.year, startWall.month - 1, startWall.day) + offset * DAY_MS);
    const year = dayStart.getUTCFullYear();
    const month = dayStart.getUTCMonth() + 1;
    const day = dayStart.getUTCDate();
    const weekday = dayStart.getUTCDay();
    const matches =
      schedule.cadence === "daily" ||
      (schedule.cadence === "weekly" && schedule.weekdays.includes(WEEKDAYS[weekday] ?? "")) ||
      (schedule.cadence === "monthly" && day === Math.min(schedule.monthday ?? 1, daysInMonth(year, month)));
    if (!matches) continue;
    const due = instantOf(year, month, day, hourOf(time), minuteOf(time), zone);
    if (due.getTime() > afterMs) return due;
  }
  return null;
};

/** True while a pause until a day still holds: through the end of that day, in the schedule's zone. */
export const pausedAt = (schedule: Schedule, at: Date, systemZone: string): boolean => {
  if (!schedule.active) return true;
  if (schedule.until === null) return false;
  const wall = wallClockAt(at, zoneOf(schedule, systemZone));
  const today = `${wall.year}-${String(wall.month).padStart(2, "0")}-${String(wall.day).padStart(2, "0")}`;
  return today <= schedule.until;
};

/** The due times between two instants, oldest first: what a closed app missed. */
export const dueBetween = (schedule: Schedule, from: Date, to: Date, systemZone: string, limit = 1000): Date[] => {
  const times: Date[] = [];
  let cursor = from;
  while (times.length < limit) {
    const due = nextDue(schedule, cursor, systemZone);
    if (due === null || due.getTime() > to.getTime()) break;
    times.push(due);
    cursor = due;
  }
  return times;
};
