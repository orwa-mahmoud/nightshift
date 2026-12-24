import { SCHEDULE_SCOPES, type ScheduleChange, type ScheduleFields, type ScheduleTarget } from "@contracts/schedules";

/** The project choice that stands for the person: a schedule of their own, run in no project. */
export const PERSON = "";

/** The text fields of `schedule.add`, which the form and an agent fill alike. */
const TEXT_FIELDS = ["name", "time", "date", "prompt", "plan", "skill", "context", "host", "model", "effort", "timezone"] as const;

const NUMBER_FIELDS = ["every", "monthday", "limit"] as const;

const filledText = (value: unknown): string | undefined => (typeof value === "string" && value.trim() !== "" ? value.trim() : undefined);

/** The schedule's own fields from a `schedule.add` call; empty values are left out. */
const fieldsOf = (args: Readonly<Record<string, unknown>>): Record<string, unknown> => {
  const fields: Record<string, unknown> = { cadence: args.cadence };
  for (const name of TEXT_FIELDS) {
    const value = filledText(args[name]);
    if (value !== undefined) fields[name] = value;
  }
  for (const name of NUMBER_FIELDS) {
    const value = args[name];
    if (typeof value === "number" && Number.isFinite(value)) fields[name] = value;
  }
  const weekdays = filledText(args.weekdays);
  if (weekdays !== undefined) fields.weekdays = weekdays.split(",").map((day) => day.trim());
  for (const name of ["overlap", "missed", "clean", "access"] as const) if (typeof args[name] === "string" && args[name] !== "") fields[name] = args[name];
  return fields;
};

/** The fields a `schedule.change` call sets: one left out stays, and an empty text takes its value off. */
export const changesOf = (args: Readonly<Record<string, unknown>>): ScheduleChange => {
  const changes: Record<string, string | number | readonly string[]> = {};
  for (const name of [...TEXT_FIELDS, "overlap", "missed", "clean", "access", "cadence"] as const) {
    const value = args[name];
    if (typeof value === "string") changes[name] = value.trim();
  }
  for (const name of NUMBER_FIELDS) {
    const value = args[name];
    if (value === "" || (typeof value === "number" && Number.isFinite(value))) changes[name] = value;
  }
  if (typeof args.weekdays === "string") changes.weekdays = args.weekdays.split(",").map((day) => day.trim()).filter((day) => day !== "");
  return changes;
};

/** A `schedule.add` call's arguments as the server's target and fields. */
export const requestOf = (args: Readonly<Record<string, unknown>>): { target: ScheduleTarget; fields: ScheduleFields } => {
  const projectId = typeof args.projectId === "string" ? args.projectId : PERSON;
  return { target: projectId === PERSON ? { scope: SCHEDULE_SCOPES.person } : { scope: SCHEDULE_SCOPES.project, projectId }, fields: fieldsOf(args) };
};
