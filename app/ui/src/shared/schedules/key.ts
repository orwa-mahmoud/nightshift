import type { ScheduleSummary } from "@contracts/schedules";
import { SCHEDULE_SCOPES } from "@contracts/schedules";

/** One name for a schedule across the person's and every project's: the same id can appear in two places. */
export const scheduleKeyOf = (schedule: Pick<ScheduleSummary, "projectId" | "id">): string => `${schedule.projectId ?? SCHEDULE_SCOPES.person}/${schedule.id}`;
