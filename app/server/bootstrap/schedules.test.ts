import { execFile } from "node:child_process";
import { mkdir, readdir, readFile, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { promisify } from "node:util";
import { fileURLToPath } from "node:url";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { AUTH, ERROR_CODES } from "../../contracts/api.js";
import type { ScheduleRunSummary, ScheduleSummary, SchedulesResponse } from "../../contracts/schedules.js";
import { SCHEDULE_PATHS } from "../../contracts/schedules.js";
import { projectIdOf } from "../domain/project.js";
import { loadConfig } from "../infrastructure/config.js";
import { type RunningApp, startApp } from "./start.js";

const run = promisify(execFile);
const repo = fileURLToPath(new URL("../../..", import.meta.url));
const plugin = join(repo, "plugins/nightshift");
const template = join(plugin, "config/nightshift-rules-template.json");

const PERSON = { scope: "person" } as const;
const DAILY = { name: "Morning check", cadence: "daily", time: "07:30", prompt: "Check the open pull requests." };

const seedProject = async (root: string): Promise<string> => {
  const project = join(root, "work");
  const state = join(project, ".nightshift");
  await mkdir(join(state, "staging/plans"), { recursive: true });
  await mkdir(join(state, "run"), { recursive: true });
  await writeFile(join(state, "state-version"), "3\n");
  await writeFile(join(state, "rules.json"), await readFile(template));
  await run("git", ["init", "-q"], { cwd: project });
  return project;
};

describe("schedules over HTTP, written through ns schedule", () => {
  let root: string;
  let config: string;
  let project: string;
  let app: RunningApp;
  let env: Record<string, string>;

  const call = async (method: string, path: string, body?: unknown) =>
    fetch(`${app.url}${path}`, {
      method,
      headers: { [AUTH.headerName]: app.key, ...(body === undefined ? {} : { "content-type": "application/json" }) },
      ...(body === undefined ? {} : { body: JSON.stringify(body) }),
    });

  const listed = async (): Promise<SchedulesResponse> => (await (await call("GET", SCHEDULE_PATHS.schedules)).json()) as SchedulesResponse;

  const only = async (): Promise<ScheduleSummary> => {
    const { schedules } = await listed();
    expect(schedules).toHaveLength(1);
    const [schedule] = schedules;
    if (schedule === undefined) throw new Error("no schedule is listed");
    return schedule;
  };

  beforeEach(async () => {
    root = await run("mktemp", ["-d", join(tmpdir(), "nightshift-schedules-XXXXXX")]).then((result) => result.stdout.trim());
    project = await seedProject(root);
    config = join(root, "config");
    await mkdir(join(config, "nightshift"), { recursive: true });
    await writeFile(join(config, "nightshift", "projects.md"), `${project}\n`);
    env = { HOME: root, XDG_CONFIG_HOME: config, NIGHTSHIFT_PLUGIN_ROOT: plugin };
    app = await startApp(loadConfig({ port: 0, openBrowser: false }, env, "linux"), { logger: false, env });
  });

  afterEach(async () => {
    await app.close();
    await run("rm", ["-rf", root]);
  });

  it("adds, changes, pauses, resumes and removes a person's schedule", async () => {
    const added = await call("POST", SCHEDULE_PATHS.schedules, { target: PERSON, fields: DAILY });
    expect(added.status).toBe(201);
    const schedule = await only();
    expect(schedule).toMatchObject({ scope: "person", projectId: null, name: "Morning check", cadence: "daily", kind: "prompt", active: true, running: false });
    expect(schedule.nextDue).not.toBeNull();
    expect(schedule.file.startsWith(join(config, "nightshift", "schedules"))).toBe(true);
    expect(await readdir(join(config, "nightshift", "schedules"))).toHaveLength(1);

    const changed = await call("POST", SCHEDULE_PATHS.action("change"), { target: PERSON, id: schedule.id, fields: { name: "Evening check" } });
    expect(changed.status).toBe(200);
    expect((await only()).name).toBe("Evening check");

    expect((await call("POST", SCHEDULE_PATHS.action("pause"), { target: PERSON, id: schedule.id, until: "2099-01-01" })).status).toBe(200);
    expect(await only()).toMatchObject({ active: false, nextDue: null });
    expect((await call("POST", SCHEDULE_PATHS.action("resume"), { target: PERSON, id: schedule.id })).status).toBe(200);
    expect((await only()).active).toBe(true);

    expect((await call("POST", SCHEDULE_PATHS.action("remove"), { target: PERSON, id: schedule.id })).status).toBe(200);
    expect((await listed()).schedules).toEqual([]);
  });

  it("lists a project's schedule with its project, and the runs ns recorded for it", async () => {
    const target = { scope: "project", projectId: projectIdOf(project) };
    expect((await call("POST", SCHEDULE_PATHS.schedules, { target, fields: { ...DAILY, cadence: "weekly", weekdays: ["mon", "thu"] } })).status).toBe(201);
    const schedule = await only();
    expect(schedule).toMatchObject({ scope: "project", projectPath: project, projectId: projectIdOf(project), cadence: "weekly" });

    const none = (await (await call("POST", SCHEDULE_PATHS.runs, { target, id: schedule.id })).json()) as { runs: ScheduleRunSummary[] };
    expect(none.runs).toEqual([]);
    await run(join(plugin, "runtime", "ns"), ["schedule", "add", "--schedule", schedule.id, "--outcome", "done", "--started", "2026-12-01T07:30:00Z", "--ended", "2026-12-01T07:42:00Z", "--tokens", "1200"], {
      cwd: project,
      env: { ...process.env, ...env },
    });
    const recorded = (await (await call("POST", SCHEDULE_PATHS.runs, { target, id: schedule.id })).json()) as { runs: ScheduleRunSummary[] };
    expect(recorded.runs).toEqual([expect.objectContaining({ started: "2026-12-01T07:30:00Z", ended: "2026-12-01T07:42:00Z", outcome: "done", tokens: 1200 })]);
  });

  it("refuses a request that names no place, no schedule, or a field ns would not take", async () => {
    const refusals = [
      await call("POST", SCHEDULE_PATHS.schedules, { fields: DAILY }),
      await call("POST", SCHEDULE_PATHS.schedules, { target: { scope: "project", projectId: "no-such-project" }, fields: DAILY }),
      await call("POST", SCHEDULE_PATHS.schedules, { target: PERSON, fields: "daily" }),
      await call("POST", SCHEDULE_PATHS.schedules, { target: PERSON, fields: { ...DAILY, cadence: "hourly" } }),
      await call("POST", SCHEDULE_PATHS.schedules, { target: PERSON, fields: { ...DAILY, name: "two\nlines" } }),
      await call("POST", SCHEDULE_PATHS.action("resume"), { target: PERSON }),
      await call("POST", SCHEDULE_PATHS.action("resume"), { target: PERSON, id: "Not an id!" }),
      await call("POST", SCHEDULE_PATHS.action("pause"), { target: PERSON, id: "ab12", until: "tomorrow" }),
      await call("POST", SCHEDULE_PATHS.action("pause"), { target: PERSON, id: "ab12", until: 20991231 }),
    ];
    for (const refused of refusals) {
      expect(refused.status).toBe(400);
      expect(await refused.json()).toMatchObject({ error: ERROR_CODES.invalidRequest, detail: expect.any(String) as unknown });
    }
    expect((await listed()).schedules).toEqual([]);
  });
});
