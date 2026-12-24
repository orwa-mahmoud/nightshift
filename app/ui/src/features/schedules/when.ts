import type { ScheduleSummary } from "@contracts/schedules";
import { WEEKDAYS } from "@contracts/schedules";
import type { NAMESPACES } from "@core/constants";
import { leftToRight } from "@core/direction";
import type { useFormat } from "@shared/format";
import type { TFunction } from "i18next";
import { isTimed } from "./problems";
import { ownZone, zoneName } from "./zones";

/** The time of day a schedule keeps, `HH:MM` on its own clock, on a day that carries it through the language's own way to write a time. */
const onSomeDay = (time: string): string => `2000-01-01T${time}`;

/** How often a schedule runs and when, such as "Weekly on Mon and Thu at 9:00 AM"; how often alone when its record says no more. */
export const whenText = (t: TFunction<typeof NAMESPACES.schedules>, format: ReturnType<typeof useFormat>, { cadence, fields }: Pick<ScheduleSummary, "cadence" | "fields">): string => {
  const { every, date, monthday } = fields;
  const often = t(`cadence.${cadence}`);
  if (cadence === "minutes" || cadence === "hours") return every === null ? often : t("when.every", { span: format.amount(every, cadence === "minutes" ? "minute" : "hour") });
  if (fields.time === null) return often;
  const time = format.time(onSomeDay(fields.time));
  if (cadence === "daily") return t("when.daily", { time });
  if (cadence === "weekly") {
    const days = WEEKDAYS.filter((day) => fields.weekdays.includes(day)).map((day) => t(`weekdays.${day}`));
    return days.length === 0 ? often : t("when.weekly", { days: format.list(days), time });
  }
  if (cadence === "monthly") return monthday === null ? often : t("when.monthly", { day: format.number(monthday), time });
  return date === null ? often : t("when.once", { date: format.calendarDate(date), time });
};

/** `whenText` for a list, whose next start is on the reader's clock: a time kept on another zone's clock names that zone. */
export const listedWhenText = (t: TFunction<typeof NAMESPACES.schedules>, format: ReturnType<typeof useFormat>, schedule: Pick<ScheduleSummary, "cadence" | "fields">): string => {
  const { time, timezone } = schedule.fields;
  const text = whenText(t, format, schedule);
  return timezone === null || time === null || !isTimed(schedule.cadence) || timezone === ownZone() ? text : `${text} (${leftToRight(zoneName(timezone))})`;
};
