import type { Cadence } from "@contracts/schedules";
import { characterCount } from "@core/cut-text";

/** The limits a schedule's fields have, as the core that keeps them checks them. */
export const NAME_MAX = 200;
export const WHOLE_MAX = 1_000_000;
export const MONTH_DAY_MAX = 31;

/** The headings a schedule's own file is divided by: a line that is one of them would cut the prompt short. */
const RECORD_HEADINGS: ReadonlySet<string> = new Set(["## Prompt", "## Context"]);

/** What the form holds, as far as it can be wrong. */
export interface ScheduleDraft {
  readonly name: string;
  readonly cadence: Cadence;
  readonly every: number | string;
  readonly time: string;
  readonly weekdays: readonly string[];
  readonly monthday: number | string;
  readonly date: string;
  readonly kind: "prompt" | "plan" | "clean";
  readonly onProject: boolean;
  readonly prompt: string;
  readonly context: string;
  readonly plan: string | null;
  readonly limit: number | string;
}

/** What is wrong with each field, by the word that says what to do about it. */
export interface ScheduleProblems {
  readonly name?: "name" | "nameLong";
  readonly every?: "every";
  readonly time?: "time";
  readonly weekdays?: "weekdays";
  readonly monthday?: "monthday";
  readonly date?: "date" | "datePast";
  readonly prompt?: "prompt" | "heading";
  readonly context?: "heading";
  readonly plan?: "plan" | "planProject";
  readonly limit?: "limit";
}

/** Whether a schedule of this kind starts at a time of day, and not every so many minutes or hours. */
export const isTimed = (cadence: Cadence): boolean => cadence !== "minutes" && cadence !== "hours";

const isWhole = (value: number | string, max: number): boolean => typeof value === "number" && Number.isInteger(value) && value >= 1 && value <= max;

const holdsHeading = (text: string): boolean => text.split(/\r?\n/).some((line) => RECORD_HEADINGS.has(line));

const nameProblem = (name: string): ScheduleProblems => {
  const written = name.trim();
  if (written === "") return { name: "name" };
  return characterCount(written) > NAME_MAX ? { name: "nameLong" } : {};
};

/** `now` is the time in the schedule's zone as `YYYY-MM-DD HH:MM`; null leaves a day that has passed alone. */
const whenProblems = ({ cadence, every, time, weekdays, monthday, date }: ScheduleDraft, now: string | null): ScheduleProblems => {
  if (!isTimed(cadence)) return isWhole(every, WHOLE_MAX) ? {} : { every: "every" };
  const onDay = (): ScheduleProblems => {
    if (cadence === "weekly" && weekdays.length === 0) return { weekdays: "weekdays" };
    if (cadence === "monthly" && !isWhole(monthday, MONTH_DAY_MAX)) return { monthday: "monthday" };
    if (cadence !== "once") return {};
    if (date === "") return { date: "date" };
    return now !== null && time !== "" && `${date} ${time}` <= now ? { date: "datePast" } : {};
  };
  return { ...(time === "" ? { time: "time" as const } : {}), ...onDay() };
};

const whatProblems = ({ kind, onProject, prompt, context, plan, limit }: ScheduleDraft): ScheduleProblems => {
  if (kind === "clean") return {};
  if (kind === "plan") {
    if (!onProject) return { plan: "planProject" };
    return plan === null ? { plan: "plan" } : {};
  }
  const said = (): ScheduleProblems => {
    if (prompt.trim() === "") return { prompt: "prompt" };
    return holdsHeading(prompt) ? { prompt: "heading" } : {};
  };
  return { ...said(), ...(holdsHeading(context) ? { context: "heading" as const } : {}), ...(limit === "" || isWhole(limit, WHOLE_MAX) ? {} : { limit: "limit" as const }) };
};

/** Every field that keeps the schedule from being saved. */
export const problemsOf = (draft: ScheduleDraft, now: string | null): ScheduleProblems => ({ ...nameProblem(draft.name), ...whenProblems(draft, now), ...whatProblems(draft) });
