import { readdir, readFile } from "node:fs/promises";
import { join } from "node:path";
import type { ScheduleRunSummary } from "../../contracts/schedules.js";
import { RUN_OUTCOMES } from "../../contracts/schedules.js";
import type { ScheduleListing, ScheduleStore } from "../application/schedules/scheduler.js";
import type { PluginLocator } from "../application/ports.js";
import { parseSchedule, readRecord, type Schedule } from "../domain/schedules/schedule.js";
import { NIGHTSHIFT_FOLDER } from "./config.js";
import { nsRunner } from "./ns-runner.js";

export const SCHEDULES_FOLDER = "schedules";
const RUNS_FOLDER = "runs";
const RECORD_FILE = /\.md$/;

const isMissing = (error: unknown): boolean => error instanceof Error && "code" in error && (error.code === "ENOENT" || error.code === "ENOTDIR");

const filesIn = async (folder: string): Promise<string[]> => {
  try {
    return (await readdir(folder, { withFileTypes: true })).filter((entry) => entry.isFile() && RECORD_FILE.test(entry.name)).map((entry) => join(folder, entry.name));
  } catch (error) {
    if (isMissing(error)) return [];
    throw new Error(`reading schedules in ${folder} failed`, { cause: error });
  }
};

const outcomeOf = (value: string | undefined): ScheduleRunSummary["outcome"] =>
  value !== undefined && (Object.values(RUN_OUTCOMES) as string[]).includes(value) ? (value as ScheduleRunSummary["outcome"]) : null;

/** One schedule's run records, newest first. */
export const readRuns = async (folder: string): Promise<ScheduleRunSummary[]> => {
  const runs: ScheduleRunSummary[] = [];
  for (const file of await filesIn(folder)) {
    const { header } = readRecord(await readFile(file, "utf8"));
    const started = header.get("started");
    if (started === undefined) continue;
    const tokens = header.get("tokens");
    runs.push({
      id: header.get("id") ?? "",
      started,
      ended: header.get("ended") ?? null,
      outcome: outcomeOf(header.get("outcome")),
      tokens: tokens === undefined ? null : Number.parseInt(tokens, 10),
      session: header.get("session") ?? null,
      shift: header.get("shift") ?? null,
    });
  }
  return runs.sort((a, b) => b.started.localeCompare(a.started));
};

const utc = (date: Date): string => `${date.toISOString().slice(0, 19)}Z`;
const ADDED_RUN = /^added run (\S+)/m;

/**
 * Schedules read from their records (each ready project's `.nightshift/schedules/`, and the
 * person's own Nightshift folder), and run records written through the plugin's `ns schedule`.
 */
export const scheduleStore = (options: {
  readonly projectPaths: () => readonly string[];
  readonly userFolder: string;
  readonly home: string;
  readonly plugin: PluginLocator;
  /** The variables that place the person's folder, so `ns` writes person schedules where the app reads them. */
  readonly env: Readonly<Record<string, string>>;
}): ScheduleStore & {
  folderOf(schedule: Pick<Schedule, "scope" | "projectPath">): string;
  ns(schedule: Pick<Schedule, "scope" | "projectPath">, args: readonly string[]): Promise<string>;
} => {
  const folderOf = (schedule: Pick<Schedule, "scope" | "projectPath">) =>
    schedule.scope === "person" || schedule.projectPath === null
      ? join(options.userFolder, SCHEDULES_FOLDER)
      : join(schedule.projectPath, NIGHTSHIFT_FOLDER, SCHEDULES_FOLDER);

  const ns = async (schedule: Pick<Schedule, "scope" | "projectPath">, args: readonly string[]): Promise<string> => {
    const located = await options.plugin.locate();
    if (!located.installed) throw new Error("the Nightshift plugin is not installed, so schedules cannot be changed");
    const scoped = schedule.scope === "person" ? [...args, "--scope", "person"] : args;
    const { stdout } = await nsRunner(located.root)(["schedule", ...scoped], { cwd: schedule.projectPath ?? options.home, env: options.env });
    return stdout;
  };

  return {
    folderOf,
    ns,
    async list(): Promise<ScheduleListing> {
      const schedules: Schedule[] = [];
      const problems: { file: string; reason: string }[] = [];
      const sources: { folder: string; projectPath: string | null }[] = [
        ...options.projectPaths().map((path) => ({ folder: folderOf({ scope: "project", projectPath: path }), projectPath: path })),
        { folder: join(options.userFolder, SCHEDULES_FOLDER), projectPath: null },
      ];
      for (const { folder, projectPath } of sources) {
        for (const file of await filesIn(folder)) {
          try {
            schedules.push(parseSchedule(await readFile(file, "utf8"), file, projectPath));
          } catch (error) {
            problems.push({ file, reason: error instanceof Error ? error.message : String(error) });
          }
        }
      }
      return { schedules, problems };
    },
    async lastRun(schedule) {
      const latest = (await readRuns(join(folderOf(schedule), RUNS_FOLDER, schedule.id)))[0];
      return latest === undefined ? null : new Date(latest.started);
    },
    async addRun(schedule, run) {
      const args = ["add", "--schedule", schedule.id, "--started", utc(run.started)];
      if (run.outcome !== undefined) args.push("--outcome", run.outcome);
      if (run.session !== undefined) args.push("--session", run.session);
      if (run.shift !== undefined) args.push("--shift", run.shift);
      const stdout = await ns(schedule, args);
      const id = ADDED_RUN.exec(stdout)?.[1];
      if (id === undefined) throw new Error(`ns schedule add did not name the new run for ${schedule.id}: ${stdout.slice(0, 200)}`);
      return id;
    },
    async openRuns(schedule) {
      return (await readRuns(join(folderOf(schedule), RUNS_FOLDER, schedule.id))).filter((run) => run.ended === null).map((run) => run.id);
    },
    async finishRun(schedule, runId, run) {
      await ns(schedule, ["change", "--run", runId, "--schedule", schedule.id, "--ended", utc(run.ended), "--outcome", run.outcome]);
    },
  };
};
