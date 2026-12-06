import { execFile } from "node:child_process";
import { cp, mkdir, readFile, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { promisify } from "node:util";
import { fileURLToPath } from "node:url";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { AUTH, ERROR_CODES } from "../../contracts/api.js";
import type { Decision, Plan, WorkerDefaults } from "../../contracts/plans.js";
import { projectIdOf } from "../domain/project.js";
import { loadConfig } from "../infrastructure/config.js";
import { type RunningApp, startApp } from "./start.js";

const run = promisify(execFile);
const repo = fileURLToPath(new URL("../../..", import.meta.url));
const plugin = join(repo, "plugins/nightshift");
const harbor = join(repo, "app/fixtures/harbor");
const template = join(plugin, "config/nightshift-rules-template.json");
const stamp = /\d{4}-\d{2}-\d{2} \d{2}:\d{2}(?::\d{2})? \(UTC[+-]\d{2}:\d{2}\)/g;
const normalize = (text: string): string => text.replace(stamp, "TIME");

const ALPHA = `# Punch List — Alpha

## Contract

Keep the contract.

## Items

- [ ] **1. Keep this.** <!-- id: aa11 -->
  - Verify: stays

- [ ] **2. Move this.** <!-- id: bb22 -->
  - Verify: the move

## Notes

Leave this note.
`;

const BETA = `# Punch List — Beta

## Items

- [ ] **1. Stay.** <!-- id: dd44 -->
  - Verify: stays in beta
`;

const PUNCH = `# Punch List — Live

## Items

- [ ] **1. Work this.** <!-- id: cc33 -->
  - Verify: a shift reads the line
`;

const DECISION = `---
kind: decision
id: k7qm
run: live
item: cc33
status: open
by:
created: 2026-11-18 07:05 (UTC+04:00)
answered:
---
# Keep the name

Leave it.
`;

const cleanEnv = (): NodeJS.ProcessEnv => {
  const env = { ...process.env };
  delete env.NIGHTSHIFT_WORKSPACE;
  delete env.NIGHTSHIFT_RUN;
  return env;
};

const ns = (script: string, project: string, args: readonly string[]) =>
  run(join(plugin, "runtime", script), ["--project", project, ...args], { cwd: project, env: cleanEnv() });

const seedProject = async (root: string): Promise<string> => {
  const project = join(root, "work");
  const state = join(project, ".nightshift");
  await mkdir(join(state, "staging/plans"), { recursive: true });
  await mkdir(join(state, "staging/records"), { recursive: true });
  await mkdir(join(state, "inbox/decisions"), { recursive: true });
  await mkdir(join(state, "runs/live"), { recursive: true });
  await mkdir(join(state, "run"), { recursive: true });
  await mkdir(join(state, "archive"), { recursive: true });
  await writeFile(join(state, "state-version"), "3\n");
  await writeFile(join(state, "rules.json"), await readFile(template));
  await writeFile(join(state, "staging/plans/alpha.md"), ALPHA);
  await writeFile(join(state, "staging/plans/beta.md"), BETA);
  await writeFile(join(state, "runs/live/punch-list.md"), PUNCH);
  await writeFile(join(state, "inbox/decisions/keep-the-name-k7qm.md"), DECISION);
  await run("git", ["init", "-q"], { cwd: project });
  await run("git", ["config", "user.email", "dev@example.com"], { cwd: project });
  await run("git", ["config", "user.name", "tester"], { cwd: project });
  return project;
};

describe("plans and decisions", () => {
  let root: string;
  let app: RunningApp;
  let project: string;
  let direct: string;
  let harborId: string;
  let projectId: string;

  const call = async (method: string, path: string, body?: unknown) => {
    const response = await fetch(`${app.url}${path}`, {
      method,
      headers: { [AUTH.headerName]: app.key, ...(body === undefined ? {} : { "content-type": "application/json" }) },
      ...(body === undefined ? {} : { body: JSON.stringify(body) }),
    });
    return response;
  };

  beforeEach(async () => {
    root = await run("mktemp", ["-d", join(tmpdir(), "nightshift-plans-XXXXXX")]).then((result) => result.stdout.trim());
    project = await seedProject(root);
    direct = join(root, "direct");
    await cp(project, direct, { recursive: true });
    const config = join(root, "config");
    await mkdir(join(config, "nightshift"), { recursive: true });
    await writeFile(join(config, "nightshift", "projects.md"), `${harbor}\n${project}\n`);
    const env = { HOME: root, XDG_CONFIG_HOME: config, NIGHTSHIFT_PLUGIN_ROOT: plugin };
    app = await startApp(loadConfig({ port: 0, openBrowser: false }, env, "linux"), { logger: false, env });
    harborId = projectIdOf(harbor);
    projectId = projectIdOf(project);
  });

  afterEach(async () => {
    await app.close();
    await run("rm", ["-rf", root]);
  });

  it("reads the fixture plans, the open decision and the shipped contract", async () => {
    const plans = (await (await call("GET", `/api/projects/${harborId}/plans`)).json()) as { plans: Plan[] };
    expect(plans.plans.map((plan) => plan.key)).toEqual(["label-the-folders", "retry-a-failed-export"]);
    expect(plans.plans[0]?.items.map((item) => item.id)).toEqual(["f1nm", "s2kp"]);
    expect(plans.plans[0]?.record).toContain("Mina Chen");
    const one = (await (await call("GET", `/api/projects/${harborId}/plans/label-the-folders`)).json()) as { plan: Plan };
    expect(one.plan.contract.includes("## Items")).toBe(false);
    const decisions = (await (await call("GET", `/api/projects/${harborId}/decisions`)).json()) as { decisions: Decision[] };
    expect(decisions.decisions.map((decision) => decision.id)).toEqual(["k7qm"]);
    expect(decisions.decisions[0]?.receipt).toBe("archive/2026-11-18/runs/export-notes/receipts/02-keep-the-column-heading-n2co.md");
    const workers = (await (await call("GET", `/api/projects/${harborId}/workers`)).json()) as { workers: WorkerDefaults };
    expect(workers.workers.helper).toEqual({ host: "", model: "", effort: "" });
    const templates = (await (await call("GET", `/api/projects/${harborId}/contract-templates`)).json()) as { templates: { id: string; text: string }[] };
    expect(templates.templates.map((entry) => entry.id)).toEqual(["punch-list"]);
    expect(templates.templates[0]?.text.startsWith("# Punch List")).toBe(true);
    const missing = await call("GET", `/api/projects/${harborId}/plans/no-such-plan`);
    expect(missing.status).toBe(404);
    expect(await missing.json()).toEqual({ error: ERROR_CODES.notFound });
  });

  it("changes a plan, a decision and who does the work the way ns does", async () => {
    const role = { role: "helper", host: "cursor", model: "grok-4.7", effort: "xhigh" };
    const posted = await call("POST", `/api/projects/${projectId}/workers`, role);
    expect(posted.status).toBe(200);
    await ns("workers.sh", direct, ["--role", "helper", "--host", "cursor", "--model", "grok-4.7", "--effort", "xhigh"]);
    expect(await readFile(join(project, ".nightshift/rules.json"), "utf8")).toBe(await readFile(join(direct, ".nightshift/rules.json"), "utf8"));

    const created = await call("POST", `/api/projects/${projectId}/plans`, { name: "Gamma" });
    expect(created.status).toBe(200);
    await ns("plan-new.sh", direct, ["--name", "Gamma"]);
    expect(await readFile(join(project, ".nightshift/staging/plans/gamma.md"), "utf8")).toBe(
      await readFile(join(direct, ".nightshift/staging/plans/gamma.md"), "utf8"),
    );

    const assigned = await call("POST", `/api/projects/${projectId}/plans/alpha/items/aa11/assignment`, {
      worker: { host: "cursor", model: "grok-4.7", effort: "xhigh" },
      review: "none",
      fallback: [{ host: "claude" }, { host: "cursor", model: "gpt-5.6-sol", effort: "xhigh" }],
    });
    expect(assigned.status).toBe(200);
    await ns("workers.sh", direct, [
      "--plan",
      "Alpha",
      "--item",
      "aa11",
      "--worker",
      "cursor model grok-4.7 effort xhigh",
      "--review",
      "none",
      "--fallback",
      "claude; cursor model gpt-5.6-sol effort xhigh",
    ]);
    expect(await readFile(join(project, ".nightshift/staging/plans/alpha.md"), "utf8")).toBe(
      await readFile(join(direct, ".nightshift/staging/plans/alpha.md"), "utf8"),
    );

    const moved = await call("POST", `/api/projects/${projectId}/plan-items`, { id: "bb22", from: "Alpha", to: "Beta" });
    expect(moved.status).toBe(200);
    await ns("plan-item.sh", direct, ["bb22", "--from", "Alpha", "--to", "Beta"]);
    expect(await readFile(join(project, ".nightshift/staging/plans/alpha.md"), "utf8")).toBe(
      await readFile(join(direct, ".nightshift/staging/plans/alpha.md"), "utf8"),
    );
    expect(await readFile(join(project, ".nightshift/staging/plans/beta.md"), "utf8")).toBe(
      await readFile(join(direct, ".nightshift/staging/plans/beta.md"), "utf8"),
    );

    const recorded = await call("POST", `/api/projects/${projectId}/plan-records`, { plan: "Gamma", action: "approved", by: "Mina Chen", note: "ship it" });
    expect(recorded.status).toBe(200);
    await ns("plan-record.sh", direct, ["--plan", "Gamma", "--action", "approved", "--by", "Mina Chen", "--note", "ship it"]);
    expect(normalize(await readFile(join(project, ".nightshift/staging/records/gamma.md"), "utf8"))).toBe(
      normalize(await readFile(join(direct, ".nightshift/staging/records/gamma.md"), "utf8")),
    );

    const answered = await call("POST", `/api/projects/${projectId}/decisions/k7qm`, { answer: "approve", by: "Mina Chen", note: "keep it" });
    expect(answered.status).toBe(200);
    await ns("decide.sh", direct, ["k7qm", "approve", "--by", "Mina Chen", "--note", "keep it"]);
    const decisionPath = ".nightshift/inbox/decisions/keep-the-name-k7qm.md";
    expect(normalize(await readFile(join(project, decisionPath), "utf8"))).toBe(normalize(await readFile(join(direct, decisionPath), "utf8")));

    const shift = await call("POST", `/api/projects/${projectId}/punch-lists/live/items/cc33/assignment`, { worker: { host: "cursor" }, review: "none" });
    expect(shift.status).toBe(200);
    await ns("workers.sh", direct, ["--run", "live", "--item", "cc33", "--worker", "cursor", "--review", "none"]);
    expect(await readFile(join(project, ".nightshift/runs/live/punch-list.md"), "utf8")).toBe(
      await readFile(join(direct, ".nightshift/runs/live/punch-list.md"), "utf8"),
    );
    const { stdout } = await run(join(plugin, "runtime/punch-list.sh"), ["--project", project, "item", "cc33"], {
      cwd: project,
      env: { ...cleanEnv(), NIGHTSHIFT_RUN: "live" },
    });
    expect(stdout).toContain("  - Worker: cursor\n");
    expect(stdout).toContain("  - Review: none\n");
  });

  it("refuses a bad request, an unknown project and a default while a shift is armed", async () => {
    expect((await call("POST", `/api/projects/${projectId}/workers`, {})).status).toBe(400);
    expect((await call("GET", `/api/projects/no-such-project/plans`)).status).toBe(404);
    await mkdir(join(project, ".nightshift/runs/live/run"), { recursive: true });
    await writeFile(join(project, ".nightshift/runs/live/run/.shift-armed"), "");
    const before = await readFile(join(project, ".nightshift/rules.json"), "utf8");
    const refused = await call("POST", `/api/projects/${projectId}/workers`, { role: "helper", host: "cursor" });
    expect(refused.status).toBe(409);
    expect(await refused.json()).toEqual({ error: ERROR_CODES.nsRefused });
    expect(await readFile(join(project, ".nightshift/rules.json"), "utf8")).toBe(before);
  });
});
