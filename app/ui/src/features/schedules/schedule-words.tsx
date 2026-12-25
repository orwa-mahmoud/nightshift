import type { ScheduleSummary } from "@contracts/schedules";
import { NAMESPACES } from "@core/constants";
import { Badge } from "@mantine/core";
import type { useFormat } from "@shared/format";
import type { TFunction } from "i18next";
import { useTranslation } from "react-i18next";

export type SchedulesT = TFunction<typeof NAMESPACES.schedules>;
export type Format = ReturnType<typeof useFormat>;

/** What a schedule does each time, with a cleanup's mode. */
export const kindText = (t: SchedulesT, schedule: ScheduleSummary): string => {
  if (schedule.kind !== "clean") return t(`kind.${schedule.kind}`);
  return t(schedule.clean === "apply" ? "kind.cleanApply" : "kind.cleanPreview");
};

const SCHEDULE_STATE_COLORS = { running: "blue", active: "teal", paused: "gray" } as const;

export const SCHEDULE_STATES = ["running", "active", "paused"] as const satisfies readonly (keyof typeof SCHEDULE_STATE_COLORS)[];

export const scheduleStateOf = (schedule: ScheduleSummary): keyof typeof SCHEDULE_STATE_COLORS => {
  if (schedule.running) return "running";
  return schedule.active ? "active" : "paused";
};

/** When a schedule runs next, or why no time is set. */
export const nextDueText = (t: SchedulesT, format: Format, schedule: ScheduleSummary): string => {
  if (schedule.nextDue !== null) return format.dateTime(schedule.nextDue);
  return schedule.active ? t("noNext") : t("whenResumed");
};

/** Whether a schedule runs now, waits for its time or is paused. */
export const ScheduleState = ({ schedule }: Readonly<{ schedule: ScheduleSummary }>) => {
  const { t } = useTranslation(NAMESPACES.schedules);
  const state = scheduleStateOf(schedule);
  return (
    <Badge variant="light" color={SCHEDULE_STATE_COLORS[state]} data-testid="schedule-state">
      {t(`state.${state}`)}
    </Badge>
  );
};
