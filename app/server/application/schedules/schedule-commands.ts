import type { ScheduleFields, ScheduleRunSummary, ScheduleTarget } from "../../../contracts/schedules.js";
import { CADENCES, SCHEDULE_SCOPES } from "../../../contracts/schedules.js";
import type { ProjectsQuery } from "../projects/projects-service.js";
import type { Scheduler } from "./scheduler.js";

export class ScheduleRequestError extends Error {
  constructor(message: string) {
    super(message);
    this.name = "ScheduleRequestError";
  }
}

export interface ScheduleWriter {
  /** Runs `ns schedule` with these arguments for a schedule in this place, and returns what it printed. */
  ns(place: { readonly scope: "project" | "person"; readonly projectPath: string | null }, args: readonly string[]): Promise<string>;
  runs(place: { readonly scope: "project" | "person"; readonly projectPath: string | null }, id: string): Promise<ScheduleRunSummary[]>;
}

const ID = /^[a-z0-9]{2,16}$/;
const DAY = /^\d{4}-\d{2}-\d{2}$/;

/** The plugin's flag for each field, so a person and an agent set a schedule with the plugin's own words. */
export const fieldFlags = (fields: ScheduleFields): string[] => {
  const flags: string[] = [];
  const add = (flag: string, value: string | number | undefined) => {
    if (value === undefined) return;
    const text = String(value);
    if (text.includes("\n") && flag !== "--prompt" && flag !== "--context") throw new ScheduleRequestError(`${flag} must be one line`);
    flags.push(flag, text);
  };
  if (fields.cadence !== undefined && !(CADENCES as readonly string[]).includes(fields.cadence)) throw new ScheduleRequestError(`cadence must be one of ${CADENCES.join(", ")}`);
  add("--name", fields.name);
  add("--cadence", fields.cadence);
  add("--every", fields.every);
  add("--time", fields.time);
  add("--weekdays", fields.weekdays?.join(","));
  add("--monthday", fields.monthday);
  add("--date", fields.date);
  add("--timezone", fields.timezone);
  add("--prompt", fields.prompt);
  add("--plan", fields.plan);
  add("--skill", fields.skill);
  add("--context", fields.context);
  add("--host", fields.host);
  add("--model", fields.model);
  add("--effort", fields.effort);
  add("--overlap", fields.overlap);
  add("--missed", fields.missed);
  add("--limit", fields.limit);
  add("--projects", fields.projects?.join(","));
  return flags;
};

/**
 * Adds, changes, pauses, resumes, removes and runs schedules. Every change goes through the plugin's
 * `ns schedule`, so the records stay the plugin's own; the scheduler then reads them again.
 */
export class ScheduleCommands {
  constructor(
    private readonly writer: ScheduleWriter,
    private readonly scheduler: Scheduler,
    private readonly projects: ProjectsQuery,
  ) {}

  async add(target: ScheduleTarget, fields: ScheduleFields): Promise<string> {
    const out = await this.writer.ns(this.#place(target), ["add", ...fieldFlags(fields)]);
    await this.scheduler.reload();
    return out;
  }

  async change(target: ScheduleTarget, id: string, fields: ScheduleFields): Promise<void> {
    await this.writer.ns(this.#place(target), ["change", this.#id(id), ...fieldFlags(fields)]);
    await this.scheduler.reload();
  }

  async pause(target: ScheduleTarget, id: string, until: string | undefined): Promise<void> {
    if (until !== undefined && !DAY.test(until)) throw new ScheduleRequestError("until must be a day, YYYY-MM-DD");
    await this.writer.ns(this.#place(target), ["pause", this.#id(id), ...(until === undefined ? [] : ["--until", until])]);
    await this.scheduler.reload();
  }

  async resume(target: ScheduleTarget, id: string): Promise<void> {
    await this.writer.ns(this.#place(target), ["resume", this.#id(id)]);
    await this.scheduler.reload();
  }

  async remove(target: ScheduleTarget, id: string): Promise<void> {
    await this.writer.ns(this.#place(target), ["remove", this.#id(id)]);
    await this.scheduler.reload();
  }

  async runNow(target: ScheduleTarget, id: string): Promise<void> {
    const place = this.#place(target);
    await this.scheduler.runNow(place.scope, this.#id(id), place.projectPath);
  }

  async runs(target: ScheduleTarget, id: string): Promise<ScheduleRunSummary[]> {
    return this.writer.runs(this.#place(target), this.#id(id));
  }

  #id(id: string): string {
    if (!ID.test(id)) throw new ScheduleRequestError(`no schedule called ${id}`);
    return id;
  }

  #place(target: ScheduleTarget): { scope: "project" | "person"; projectPath: string | null } {
    if (target.scope === SCHEDULE_SCOPES.person) return { scope: "person", projectPath: null };
    const project = this.projects.list().projects.find((candidate) => candidate.id === target.projectId);
    if (project === undefined) throw new ScheduleRequestError(`no project ${target.projectId ?? ""} in the person's project list`);
    return { scope: "project", projectPath: project.path };
  }
}
