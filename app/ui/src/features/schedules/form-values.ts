import { seatOf } from "@contracts/agents";
import { type Cadence, SCHEDULE_ACCESS, type ScheduleAccess, type ScheduleSummary } from "@contracts/schedules";
import { dayKey } from "@core/format";
import type { SeatParts } from "@shared/agents/use-seat-offer";
import { type CLEAN_MODES, MISSED, OVERLAPS } from "@shared/schedules/choices";
import { isTimed, problemsOf, type ScheduleDraft, type ScheduleProblems } from "./problems";
import { PERSON } from "./schedule-arguments";
import { clockIn } from "./zones";

/** The agent whose sandbox a schedule's access opens; the others keep the access they are set to themselves. */
const SANDBOXED_HOST = "codex";

/** The time of day a new schedule starts at until the person says another. */
const FIRST_TIME = "09:00";

/** A new schedule already set to start one project's plan. */
export interface PlanPreset {
  readonly projectId: string;
  readonly plan: string;
}

/** Everything a schedule's form holds, as the person left each field. */
export interface ScheduleValues {
  readonly name: string;
  /** The project it belongs to, or the person. */
  readonly where: string;
  readonly cadence: Cadence;
  readonly every: number | string;
  readonly time: string;
  readonly weekdays: string[];
  readonly monthday: number | string;
  readonly date: string;
  readonly kind: ScheduleSummary["kind"];
  readonly cleanMode: (typeof CLEAN_MODES)[number];
  readonly prompt: string;
  readonly plan: string | null;
  readonly skill: string;
  readonly context: string;
  readonly seat: SeatParts;
  readonly timezone: string;
  readonly access: ScheduleAccess;
  readonly overlap: string;
  readonly missed: string;
  readonly limit: number | string;
}

/** Sets some of the form's fields and leaves the rest. */
export type ChangeValues = (change: Partial<ScheduleValues>) => void;

/** The next day on which the clock reaches `time`: today while it is still to come, else tomorrow. */
const nextDayAt = (time: string): string => {
  const now = new Date();
  const isPast = time <= `${String(now.getHours()).padStart(2, "0")}:${String(now.getMinutes()).padStart(2, "0")}`;
  return dayKey(new Date(now.getFullYear(), now.getMonth(), now.getDate() + (isPast ? 1 : 0)));
};

/** How a new schedule repeats and what it does: every day, a prompt; or once, the plan it is made for. */
const kindOfNew = (preset: PlanPreset | null): Pick<ScheduleValues, "cadence" | "kind"> => (preset === null ? { cadence: "daily", kind: "prompt" } : { cadence: "once", kind: "plan" });

/** What the form of a new schedule starts with. */
const newValues = (preset: PlanPreset | null): ScheduleValues => ({
  ...kindOfNew(preset),
  name: preset?.plan ?? "",
  where: preset?.projectId ?? PERSON,
  every: 30,
  time: FIRST_TIME,
  weekdays: ["mon"],
  monthday: 1,
  date: nextDayAt(FIRST_TIME),
  cleanMode: "preview",
  prompt: "",
  plan: preset?.plan ?? null,
  skill: "",
  context: "",
  seat: { host: "", model: "", effort: "" },
  timezone: "",
  access: SCHEDULE_ACCESS.project,
  overlap: OVERLAPS[0],
  missed: MISSED[0],
  limit: "",
});

/** What the form starts with: the saved schedule's own values, and a new one's where it has none. */
export const valuesOf = (schedule: ScheduleSummary | null, preset: PlanPreset | null): ScheduleValues => {
  const fresh = newValues(preset);
  if (schedule === null) return fresh;
  const { fields } = schedule;
  return {
    name: schedule.name,
    where: schedule.projectId ?? PERSON,
    cadence: schedule.cadence,
    kind: schedule.kind,
    every: fields.every ?? fresh.every,
    time: fields.time ?? fresh.time,
    weekdays: fields.weekdays.length === 0 ? fresh.weekdays : [...fields.weekdays],
    monthday: fields.monthday ?? fresh.monthday,
    date: fields.date ?? fresh.date,
    cleanMode: schedule.clean ?? fresh.cleanMode,
    prompt: fields.prompt ?? "",
    plan: fields.plan ?? null,
    skill: fields.skill ?? "",
    context: fields.context ?? "",
    seat: { host: schedule.host ?? "", model: schedule.model ?? "", effort: schedule.effort ?? "" },
    timezone: fields.timezone ?? "",
    access: schedule.access ?? fresh.access,
    overlap: fields.overlap,
    missed: fields.missed,
    limit: fields.limit ?? "",
  };
};

/** Whether the schedule belongs to a project, and not to the person. */
export const isOnProject = ({ where }: Pick<ScheduleValues, "where">): boolean => where !== PERSON;

/** What the schedule does each time. Cleaner runs on a project, so one of the person's is never a cleanup. */
export const doesOf = (values: Pick<ScheduleValues, "kind" | "where">): ScheduleDraft["kind"] => {
  if (values.kind === "clean") return isOnProject(values) ? "clean" : "prompt";
  return values.kind === "plan" ? "plan" : "prompt";
};

/** Whether the schedule's prompt runs on an agent whose access the person chooses. */
export const choosesAccess = (values: ScheduleValues): boolean => doesOf(values) === "prompt" && (values.seat.host === "" || seatOf(values.seat.host)?.host === SANDBOXED_HOST);

/** What is wrong with the form now. The one time a saved schedule runs may have passed, and stays while it is as it was saved. */
export const wrongWith = (values: ScheduleValues, schedule: ScheduleSummary | null): ScheduleProblems => {
  const saved = schedule?.fields;
  const isSameTime = saved?.date === values.date && saved.time === values.time && (saved.timezone ?? "") === values.timezone;
  return problemsOf({ ...values, kind: doesOf(values), onProject: isOnProject(values) }, isSameTime ? null : clockIn(values.timezone));
};

const numberIn = (value: number | string): number | undefined => (typeof value === "number" ? value : undefined);

/** What the schedule does each time, with only the fields that kind of schedule takes. */
const whatOf = (values: ScheduleValues, isNew: boolean): Record<string, unknown> => {
  const { cleanMode, plan, prompt, access, skill, context, seat, overlap, limit } = values;
  const does = doesOf(values);
  if (does === "clean") return { clean: cleanMode };
  if (does === "plan") return { plan: plan ?? "", ...seat };
  return { prompt, ...(choosesAccess(values) ? { access } : {}), skill, context, ...seat, overlap, limit: numberIn(limit) ?? (isNew ? undefined : "") };
};

/** Everything the form says of the schedule, as the actions that save it take it. */
export const argumentsOf = (values: ScheduleValues, isNew: boolean): Record<string, unknown> => {
  const { name, cadence, where, time, timezone, every, weekdays, monthday, date, missed } = values;
  return {
    name,
    cadence,
    projectId: where,
    ...(isTimed(cadence) ? { time, timezone } : { every: numberIn(every) }),
    ...(cadence === "weekly" ? { weekdays: weekdays.join(",") } : {}),
    ...(cadence === "monthly" ? { monthday: numberIn(monthday) } : {}),
    ...(cadence === "once" ? { date } : {}),
    ...whatOf(values, isNew),
    missed,
  };
};
