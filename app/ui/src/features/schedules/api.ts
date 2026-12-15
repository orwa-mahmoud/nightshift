import type { ScheduleFields, ScheduleRunSummary, ScheduleSummary, ScheduleTarget, SchedulesResponse } from "@contracts/schedules";
import { SCHEDULE_PATHS, SCHEDULE_SCOPES } from "@contracts/schedules";
import { QUERY_KEYS } from "@core/constants";
import { getJson, sendJson } from "@shared/api/client";
import { useQuery } from "@tanstack/react-query";

type Verb = "pause" | "resume" | "remove" | "run";

export const useSchedules = () => useQuery({ queryKey: QUERY_KEYS.schedules, queryFn: ({ signal }) => getJson<SchedulesResponse>(SCHEDULE_PATHS.schedules, signal) });

/** Where a schedule's records live, as the server's routes name it. */
export const targetOf = (schedule: Pick<ScheduleSummary, "scope" | "projectId">): ScheduleTarget =>
  schedule.scope === SCHEDULE_SCOPES.person || schedule.projectId === null ? { scope: SCHEDULE_SCOPES.person } : { scope: SCHEDULE_SCOPES.project, projectId: schedule.projectId };

/** One name for a schedule across the person's and every project's: the same id can appear in two places. */
export const scheduleKeyOf = (schedule: Pick<ScheduleSummary, "projectId" | "id">): string => `${schedule.projectId ?? SCHEDULE_SCOPES.person}/${schedule.id}`;

export const useScheduleRuns = (schedule: ScheduleSummary | null) =>
  useQuery({
    queryKey: QUERY_KEYS.scheduleRuns(schedule?.scope ?? "", schedule?.projectId ?? null, schedule?.id ?? ""),
    queryFn: () =>
      schedule === null
        ? Promise.resolve({ runs: [] })
        : sendJson<{ runs: ScheduleRunSummary[] }>(SCHEDULE_PATHS.runs, "POST", { target: targetOf(schedule), id: schedule.id }),
    enabled: schedule !== null,
  });

export const addSchedule = (target: ScheduleTarget, fields: ScheduleFields) => sendJson<{ schedules: ScheduleSummary[] }>(SCHEDULE_PATHS.schedules, "POST", { target, fields });

export const actOnSchedule = (verb: Verb, schedule: ScheduleSummary) =>
  sendJson<{ schedules: ScheduleSummary[] }>(SCHEDULE_PATHS.action(verb), "POST", { target: targetOf(schedule), id: schedule.id });
