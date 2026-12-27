import { execFile } from "node:child_process";
import { mkdir, readFile, readdir, rm, utimes, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { promisify } from "node:util";
import { fileURLToPath } from "node:url";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { AUTH } from "../contracts/api.js";
import type { ScheduleStart, ScheduleSummary, SchedulesResponse } from "../contracts/schedules.js";
import { SCHEDULE_PATHS } from "../contracts/schedules.js";
import { nsChildEnv, nsCommand, personEnv, projectIdOf, removeFolder, startServer, temporaryFolder, type RunningServer } from "./support/server.js";
import { writeList } from "./support/lists.js";

const run = promisify(execFile);
const repo = fileURLToPath(new URL("../..", import.meta.url));
const plugin = join(repo, "plugins/nightshift");
const template = join(plugin, "config/nightshift-rules-template.json");

const PERSON = { scope: "person" } as const;
const DAILY = { name: "Morning check", cadence: "daily", time: "07:30", prompt: "Check the open pull requests." };

const seedProject = async (root: string): Promise<string> => {
  const project = join(root, "work");
  const state = join(project, ".nightshift");
  await mkdir(join(state, "plans"), { recursive: true });
  await mkdir(join(state, "runtime"), { recursive: true });
  await writeFile(join(state, "state-version"), "5\n");
  await writeFile(join(state, "rules.json"), await readFile(template));
  await run("git", ["init", "-q"], { cwd: project });
  return project;
};

describe("schedules over HTTP, written through ns schedule", () => {
  let root: string;
  let config: string;
  let project: string;
  let app: RunningServer;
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
    root = await temporaryFolder("nightshift-schedules-");
    project = await seedProject(root);
    config = join(root, "config");
    await mkdir(join(config, "nightshift"), { recursive: true });
    await writeFile(join(config, "nightshift", "projects.md"), `${project}\n`);
    env = { HOME: root, XDG_CONFIG_HOME: config, NIGHTSHIFT_PLUGIN_ROOT: plugin };
    app = await startServer(env, ["--schedules"]);
  });

  afterEach(async () => {
    await app.close();
    await removeFolder(root);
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

    const none = (await (await call("POST", SCHEDULE_PATHS.starts, { target, id: schedule.id })).json()) as { starts: ScheduleStart[] };
    expect(none.starts).toEqual([]);
    await run(...nsCommand(["schedule", "add", "--schedule", schedule.id, "--outcome", "done", "--started", "2026-12-01T07:30:00Z", "--ended", "2026-12-01T07:42:00Z", "--tokens", "1200"]), {
      cwd: project,
      env: personEnv({ ...nsChildEnv(), ...env }),
    });
    const recorded = (await (await call("POST", SCHEDULE_PATHS.starts, { target, id: schedule.id })).json()) as { starts: ScheduleStart[] };
    expect(recorded.starts).toEqual([expect.objectContaining({ started: "2026-12-01T07:30:00Z", ended: "2026-12-01T07:42:00Z", outcome: "done", tokens: 1200 })]);
  });

  it("leaves a plan's shift going when the app closes, and records its prompts as stopped", async () => {
    const target = { scope: "project", projectId: projectIdOf(project) };
    expect((await call("POST", SCHEDULE_PATHS.schedules, { target, fields: DAILY })).status).toBe(201);
    const schedule = await only();
    for (const [began, name] of [["--shift", "night"], ["--session", "a-conversation"]] as const) {
      await run(...nsCommand(["schedule", "add", "--schedule", schedule.id, began, name]), { cwd: project, env: personEnv({ ...nsChildEnv(), ...env }) });
    }
    await app.close();
    app = await startServer(env, ["--schedules"]);
    const { starts: runs } = (await (await call("POST", SCHEDULE_PATHS.starts, { target, id: schedule.id })).json()) as { starts: ScheduleStart[] };
    expect(runs).toHaveLength(2);
    expect(runs.find((start) => start.shift === "night")).toMatchObject({ ended: null, outcome: null });
    expect(runs.find((start) => start.session === "a-conversation")).toMatchObject({ outcome: "stopped" });
  });

  it("ends a plan's run when its shift leaves its work, with when that was and what it used", async () => {
    const target = { scope: "project", projectId: projectIdOf(project) };
    expect((await call("POST", SCHEDULE_PATHS.schedules, { target, fields: DAILY })).status).toBe(201);
    const schedule = await only();
    const shift = join(project, ".nightshift", "shifts", "night");
    await mkdir(join(shift, "runtime", "usage"), { recursive: true });
    await writeList(shift, "# Punch List — Night\n\n## Items\n\n- [x] **1. Tidy the logs.** <!-- id: k7q2 -->\n");
    await writeFile(join(shift, "runtime", ".shift-armed"), "");
    await writeFile(join(shift, "runtime", "usage", "segments.tsv"), "/t.jsonl\tclaude\tclaude-haiku-5-5\ttranscript\t1\tinput=0,output=0\tinput=40,cache_read=9000,output=1500\n");
    await run(...nsCommand(["schedule", "add", "--schedule", schedule.id, "--shift", "night"]), { cwd: project, env: personEnv({ ...nsChildEnv(), ...env }) });
    await app.close();
    app = await startServer(env, ["--schedules"]);
    const runs = async () => ((await (await call("POST", SCHEDULE_PATHS.starts, { target, id: schedule.id })).json()) as { starts: ScheduleStart[] }).starts;
    expect(await only()).toMatchObject({ running: true });
    expect(await runs()).toEqual([expect.objectContaining({ shift: "night", ended: null, outcome: null })]);

    await writeFile(join(shift, "runtime", ".ended"), `endedAt=${String(Date.parse("2026-12-12T04:10:00Z") / 1000)}\n`);
    await rm(join(shift, "runtime", ".shift-armed"));
    await expect.poll(runs, { timeout: 15_000 }).toEqual([expect.objectContaining({ shift: "night", ended: "2026-12-12T04:10:00Z", outcome: "done", tokens: 1540 })]);
    expect(await only()).toMatchObject({ running: false });
  });

  it("records the times a closed app missed as one stretch, none dropped, however long it was closed", async () => {
    expect((await call("POST", SCHEDULE_PATHS.schedules, { target: PERSON, fields: { name: "Hourly check", cadence: "hours", every: 1, prompt: "Check.", missed: "skip" } })).status).toBe(201);
    const schedule = await only();
    const record = await readFile(schedule.file, "utf8");
    // Made a week ago and never run: the app was closed for every hourly time since.
    await writeFile(schedule.file, record.replace(/^created: .*$/m, "created: 2026-12-01 00:00 (UTC+00:00)"));
    const madeAt = new Date("2026-12-01T00:00:00Z");
    await utimes(schedule.file, madeAt, madeAt);
    await app.close();
    app = await startServer(env, ["--schedules"]);
    const target = { scope: "person" };
    const missed = async () => ((await (await call("POST", SCHEDULE_PATHS.starts, { target, id: schedule.id })).json()) as { starts: ScheduleStart[] }).starts;
    await expect.poll(missed, { timeout: 15_000 }).toHaveLength(1);
    const [stretch] = await missed();
    expect(stretch).toMatchObject({ outcome: "missed", started: "2026-12-01T01:00:00Z" });
    expect(Date.parse(stretch?.ended ?? "") - Date.parse("2026-12-01T01:00:00Z")).toBeGreaterThan(50 * 3_600_000);
  });

  it("is run by one app alone, and by an isolated one only when asked", async () => {
    const target = { scope: "project", projectId: projectIdOf(project) };
    expect((await call("POST", SCHEDULE_PATHS.schedules, { target, fields: DAILY })).status).toBe(201);
    const schedule = await only();
    await run(...nsCommand(["schedule", "add", "--schedule", schedule.id, "--session", "at-work"]), { cwd: project, env: personEnv({ ...nsChildEnv(), ...env }) });
    const outcome = async (at: RunningServer): Promise<string | null | undefined> => {
      const reply = await fetch(`${at.url}${SCHEDULE_PATHS.starts}`, { method: "POST", headers: { [AUTH.headerName]: at.key, "content-type": "application/json" }, body: JSON.stringify({ target, id: schedule.id }) });
      return ((await reply.json()) as { starts: ScheduleStart[] }).starts[0]?.outcome;
    };
    // The first app runs it: neither an isolated one nor another that asks closes its start.
    const isolated = await startServer(env);
    const asking = await startServer(env, ["--schedules"]);
    try {
      expect(asking.log()).toContain("another app runs your schedules");
      expect([await outcome(isolated), await outcome(asking)]).toEqual([null, null]);
      expect((await only()).id).toBe(schedule.id);
      // Once the first is gone the one that asked takes over, and settles what was left.
      await app.close();
      await expect.poll(() => outcome(asking), { timeout: 10_000 }).toBe("stopped");
      expect(isolated.log()).not.toContain("schedule");
    } finally {
      await isolated.close();
      await asking.close();
    }
  });
});
