import { execFile } from "node:child_process";
import { cp, mkdir, readFile, realpath, writeFile } from "node:fs/promises";
import { dirname, join } from "node:path";
import { promisify } from "node:util";
import { fileURLToPath } from "node:url";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { AUTH, ERROR_CODES } from "../contracts/api.js";
import { CHARACTER_PATHS, type CharacterResponse } from "../contracts/characters.js";
import { ASK_OWNER_SHIFT, PLAN_LACKS, PLAN_PLACES } from "../contracts/plans.js";
import type { AskOwnerSettings, Decision, DecisionAnsweredBody, Plan, PlanAgentsResponse, PlanEdit, AgentDefaults, AgentDefaultsResponse, HeldProfileAnswer, PermissionsResponse, RuleSettingsResponse, StartOptions, TemplatesResponse, WorktreeSettings } from "../contracts/plans.js";
import type { ShiftsResponse } from "../contracts/shifts.js";
import { SKILL_PATHS } from "../contracts/skills.js";
import { fakeAgentPath, nsCommand, personEnv, projectIdOf, registerProjects, removeFolder, shut, startServer, temporaryFolder, type RunningServer } from "./support/server.js";
import { itemFiles, readList, writeList } from "./support/lists.js";

const run = promisify(execFile);
const repo = fileURLToPath(new URL("../..", import.meta.url));
const plugin = join(repo, "plugins/nightshift");
const harbor = join(repo, "app/fixtures/harbor");
const template = join(plugin, "config/nightshift-rules-template.json");
const stamp = /\d{4}-\d{2}-\d{2} \d{2}:\d{2}(?::\d{2})? \(UTC[+-]\d{2}:\d{2}\)/g;
const normalize = (text: string): string => text.replace(stamp, "TIME");

const ALPHA = `# Punch List — Alpha

## Contract

Keep the contract.

## Notes

Leave this note.

## Items

- [ ] **1. Keep this.** <!-- id: aa11 -->
  - Verify: stays
- [ ] **2. Move this.** <!-- id: bb22 -->
  - Verify: the move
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

const seedProject = async (root: string): Promise<string> => {
  const project = join(root, "work");
  const state = join(project, ".nightshift");
  await mkdir(join(state, "plans/alpha"), { recursive: true });
  await mkdir(join(state, "plans/beta"), { recursive: true });
  await mkdir(join(state, "inbox/decisions"), { recursive: true });
  await mkdir(join(state, "shifts/live"), { recursive: true });
  await mkdir(join(state, "runtime"), { recursive: true });
  await mkdir(join(state, "archive"), { recursive: true });
  await writeFile(join(state, "state-version"), "5\n");
  await writeFile(join(state, "rules.json"), await readFile(template));
  await writeList(join(state, "plans/alpha"), ALPHA);
  await writeList(join(state, "plans/beta"), BETA);
  await writeList(join(state, "shifts/live"), PUNCH);
  await writeFile(join(state, "inbox/decisions/keep-the-name-k7qm.md"), DECISION);
  await run("git", ["init", "-q"], { cwd: project });
  await run("git", ["config", "user.email", "dev@example.com"], { cwd: project });
  await run("git", ["config", "user.name", "tester"], { cwd: project });
  return project;
};

describe("plans and decisions", () => {
  let root: string;
  let app: RunningServer;
  let project: string;
  let direct: string;
  let harborId: string;
  let projectId: string;
  /** The home and the settings folder the app runs with; a command from the terminal has the same. */
  let person: Record<string, string>;

  const ns = (verb: string, folder: string, args: readonly string[]) => {
    const env = { ...process.env, ...personEnv(person) };
    delete env.NIGHTSHIFT_WORKSPACE;
    delete env.NIGHTSHIFT_SHIFT;
    return run(...nsCommand([verb, "--project", folder, ...args]), { cwd: folder, env });
  };

  const call = async (method: string, path: string, body?: unknown) => {
    const response = await fetch(`${app.url}${path}`, {
      method,
      headers: { [AUTH.headerName]: app.key, ...(body === undefined ? {} : { "content-type": "application/json" }) },
      ...(body === undefined ? {} : { body: JSON.stringify(body) }),
    });
    // Read in full, also where a test looks at the status alone: an answer left half read breaks when the app closes.
    return new Response(await response.arrayBuffer(), response);
  };

  beforeEach(async () => {
    root = await temporaryFolder("nightshift-plans-");
    project = await seedProject(root);
    direct = join(root, "direct");
    await cp(project, direct, { recursive: true });
    const sample = join(root, "harbor");
    await cp(harbor, sample, { recursive: true });
    const config = await registerProjects(root, [sample, project]);
    person = { HOME: root, XDG_CONFIG_HOME: config };
    const env = { ...person, NIGHTSHIFT_PLUGIN_ROOT: plugin };
    // What a plan may name depends on the agents installed, so the test brings its own.
    const agents = await fakeAgentPath(join(root, "bin"), "claude", join(root, "agent-args.json"));
    app = await startServer({ ...env, ...agents });
    harborId = projectIdOf(sample);
    projectId = projectIdOf(project);
  });

  afterEach(async () => {
    await app.close();
    await removeFolder(root);
  });

  it("keeps merged worktrees for a project or one of its runs, and hands a run's own choice back", async () => {
    const path = `/api/projects/${projectId}/worktrees`;
    const liveRun = ((await (await call("GET", `/api/projects/${projectId}/shifts`)).json()) as ShiftsResponse).shifts.find((candidate) => candidate.id.includes("live"));
    const runPath = `${path}?${ASK_OWNER_SHIFT}=${encodeURIComponent(liveRun?.id ?? "")}`;
    const read = async (response: Promise<Response>) => ((await (await response).json()) as WorktreeSettings).autoRemoveMerged;

    expect((await read(call("GET", path))).value).toBe(true);
    expect(await read(call("POST", runPath, { autoRemoveMerged: false }))).toEqual({ value: false, source: "shift" });
    expect((await read(call("GET", path))).value).toBe(true);
    expect(await read(call("POST", path, { autoRemoveMerged: false }))).toEqual({ value: false, source: "rules" });
    expect(await read(call("POST", runPath, { autoRemoveMerged: null }))).toEqual({ value: false, source: "rules" });
    expect((await call("POST", path, { autoRemoveMerged: "yes" })).status).toBe(400);
  });

  it("names the item each decision came up in by its title, whether its shift is live or filed", async () => {
    const titles = async (id: string) => ((await (await call("GET", `/api/projects/${id}/decisions`)).json()) as { decisions: Decision[] }).decisions.map((decision) => [decision.id, decision.itemTitle]);
    expect(await titles(projectId)).toEqual([["k7qm", "1. Work this."]]);
    expect(await titles(harborId)).toContainEqual(["n4rv", "2. Keep the column heading."]);
  });

  it("asks live: the settings a project and a run keep, one answer that takes effect once, and a late one as a follow-up", async () => {
    const asked = (id: string, until: number, onTimeout: string) =>
      `---\nkind: decision\nid: ${id}\nrun: live\nstatus: open\ncreated: 2026-11-18 07:05 (UTC+04:00)\nask-until: ${String(until)}\non-timeout: ${onTimeout}\nask-state: shown\n---\n# Pick the store ${id}\n\nDefault: the first.\n`;
    const decisionsDir = join(project, ".nightshift/shifts/live/inbox/decisions");
    await mkdir(decisionsDir, { recursive: true });
    const soon = Math.floor(Date.now() / 1000) + 600;
    await writeFile(join(decisionsDir, "pick-the-store-l1ve.md"), asked("l1ve", soon, "default"));
    await writeFile(join(decisionsDir, "pick-the-store-l8te.md"), asked("l8te", soon - 900, "default"));
    const settingsPath = `/api/projects/${projectId}/ask-owner`;
    const liveRun = ((await (await call("GET", `/api/projects/${projectId}/shifts`)).json()) as ShiftsResponse).shifts.find((candidate) => candidate.id.includes("live"));
    expect(liveRun).toBeDefined();

    expect((await (await call("GET", settingsPath)).json()) as AskOwnerSettings).toMatchObject({ mode: { value: "default" }, onTimeout: { value: "default", source: "built-in" } });
    const project1 = (await (await call("POST", settingsPath, { mode: "ask", waitMinutes: 3 })).json()) as AskOwnerSettings;
    expect(project1).toEqual({ mode: { value: "ask", source: "rules" }, waitMinutes: { value: 3, source: "rules" }, onTimeout: { value: "default", source: "built-in" } });
    const runPath = `${settingsPath}?${ASK_OWNER_SHIFT}=${encodeURIComponent(liveRun?.id ?? "")}`;
    const run1 = (await (await call("POST", runPath, { onTimeout: "wait" })).json()) as AskOwnerSettings;
    expect(run1).toEqual({ mode: { value: "ask", source: "rules" }, waitMinutes: { value: 3, source: "rules" }, onTimeout: { value: "wait", source: "shift" } });
    expect(((await (await call("GET", settingsPath)).json()) as AskOwnerSettings).onTimeout).toEqual({ value: "default", source: "built-in" });
    expect(((await (await call("POST", runPath, { unset: ["onTimeout"] })).json()) as AskOwnerSettings).onTimeout.source).toBe("built-in");
    expect((await call("POST", settingsPath, { mode: "loud" })).status).toBe(400);
    expect((await call("POST", settingsPath, { waitMinutes: 0 })).status).toBe(400);

    const listed = ((await (await call("GET", `/api/projects/${projectId}/decisions`)).json()) as { decisions: Decision[] }).decisions;
    expect(listed.find((decision) => decision.id === "l1ve")?.ask).toEqual({ until: soon, onTimeout: "default", state: "shown" });
    expect(listed.find((decision) => decision.id === "k7qm")?.ask).toBeNull();

    // Two windows answer at once; the first is the answer, and its own retry changes nothing.
    const first = { answer: "approve", by: "Mina Chen", note: "The first.", submission: "window-a-1" };
    expect((await call("POST", `/api/projects/${projectId}/decisions/l1ve`, first)).status).toBe(200);
    expect((await call("POST", `/api/projects/${projectId}/decisions/l1ve`, first)).status).toBe(200);
    const second = await call("POST", `/api/projects/${projectId}/decisions/l1ve`, { answer: "reject", by: "Sam", submission: "window-b-1" });
    expect(second.status).toBe(409);
    const lost = (await second.json()) as DecisionAnsweredBody;
    expect(lost.error).toBe(ERROR_CODES.decisionAnswered);
    expect(lost.decision).toMatchObject({ id: "l1ve", state: "approved", by: "Mina Chen", followUp: false });

    // An answer that comes after the default shipped is a follow-up, once.
    const late = { answer: "answer", by: "Mina Chen", note: "Use the second.", submission: "window-a-2" };
    const lateAnswer = await call("POST", `/api/projects/${projectId}/decisions/l8te`, late);
    expect(((await lateAnswer.json()) as { decision: Decision }).decision).toMatchObject({ state: "answered", followUp: true });
    expect((await call("POST", `/api/projects/${projectId}/decisions/l8te`, late)).status).toBe(200);
    expect((await call("POST", `/api/projects/${projectId}/decisions/l8te`, { answer: "answer", submission: "window-a-3" })).status).toBe(400);

    const messages = await readFile(join(project, ".nightshift/shifts/live/inbox/messages.md"), "utf8");
    expect(messages.split("\n## Owner").length - 1).toBe(2);
    expect(messages).toContain("Answer to the decision 'Pick the store l1ve' (l1ve): approved. The first.");
    expect(messages).toContain("(l8te): answered. Use the second. This answer came after the default was applied: it is a follow-up.");
  });

  it("keeps one character twice in a plan with other models and opposite skills, over a reopen, a change from the terminal and a retirement", async () => {
    const at = `/api/projects/${projectId}/plans/alpha`;
    for (const key of ["pdf", "charts"]) expect((await call("POST", SKILL_PATHS.skills, { key, description: `What ${key} is for.`, instructions: "Read." })).ok).toBe(true);
    const skill = (key: string) => ({ source: "personal", key });
    const made = (await (await call("POST", CHARACTER_PATHS.characters, { name: "Ada", skills: [{ ...skill("pdf"), enabled: true }, { ...skill("charts"), enabled: false }], preferredSeats: [{ host: "claude", connection: null, model: "opus", effort: null }] })).json()) as CharacterResponse;
    const ada = { id: made.character.id, name: "Ada" };
    const builder = { host: "claude", character: ada, skills: [{ ...skill("pdf"), on: false }] };
    const review = { host: "codex", model: "gpt-5", character: ada, skills: [{ ...skill("charts"), on: true }] };
    expect((await call("POST", `${at}/items/aa11/assignment`, { builder, review: [review, { host: "claude" }], reviewing: "everyone" })).status).toBe(200);
    expect((await call("POST", `${at}/edits`, { op: "roles", fallback: [{ host: "codex", character: ada }] })).status).toBe(200);
    expect((await call("POST", `${at}/edits`, { op: "competition", item: "bb22", count: 2, candidates: [null, builder], judge: { person: true, coordinator: false, agents: [review, { host: "claude" }] }, strategy: "majority" })).status).toBe(200);
    // A change of one line from the terminal leaves the others.
    await ns("agents", project, ["--plan", "Alpha", "--item", "aa11", "--builder", `claude model haiku as "Ada" (${ada.id})`]);

    const { plan } = (await (await call("GET", at)).json()) as { plan: Plan };
    const [first, second] = plan.items;
    expect(first).toMatchObject({ builder: { host: "claude", model: "haiku", character: ada }, review: [review, { host: "claude" }], reviewing: "everyone", what: null, verify: "stays", assigned: { builder: 1, reviewer: 2 } });
    expect(plan.roles.fallback).toEqual([{ host: "codex", character: ada }]);
    expect(second?.competition).toMatchObject({ candidates: [null, builder], judge: { person: true, agents: [review, { host: "claude" }] }, strategy: "majority" });
    expect(second?.what).toBeNull();
    expect(plan.assigned).toEqual({ coordinator: 1, builder: 3, reviewer: 2, judge: 2 });

    const who = async () => ((await (await call("GET", `${at}/agents`)).json()) as PlanAgentsResponse).agents;
    const reviewer = (await who()).find((agent) => agent.place === PLAN_PLACES.reviewer);
    expect(reviewer).toMatchObject({ item: 1, model: { value: "gpt-5", from: "assignment" }, skills: [skill("pdf"), skill("charts")] });
    expect(reviewer?.problems.filter((problem) => !("host" in problem))).toEqual([]);
    const candidate = (await who()).find((agent) => agent.place === PLAN_PLACES.candidate && agent.number === 2);
    expect(candidate).toMatchObject({ item: 2, model: { value: "opus", from: "character" }, skills: [] });
    // What the plan's lines leave open is built by the default agent of its own settings.
    const planSettings = `/api/projects/${projectId}/settings?plan=alpha`;
    expect((await call("POST", planSettings, { name: "agents.builder", value: { host: "claude", model: "haiku", effort: "" } })).status).toBe(200);
    const open = (await who()).find((agent) => agent.place === PLAN_PLACES.candidate && agent.number === 1);
    expect(open).toMatchObject({ item: 2, host: { value: "claude", from: "plan" }, model: { value: "haiku", from: "plan" } });
    expect((await call("POST", planSettings, { name: "agents.builder", reset: true })).status).toBe(200);
    const { stdout } = await ns("agents", project, ["--plan", "Alpha", "--item", "aa11"]);
    expect(stdout).toContain(`review codex model gpt-5 as "Ada" (${ada.id}) with personal/charts`);

    expect((await call("PATCH", CHARACTER_PATHS.character(ada.id), { retired: true })).ok).toBe(true);
    expect((await who()).find((agent) => agent.place === PLAN_PLACES.builder)?.problems).toContainEqual({ kind: "retired-character", from: "assignment", character: ada });
    // The plan holds the character by name and id alone.
    expect(await readList(join(project, ".nightshift/plans/alpha"))).not.toContain("What pdf is for.");
  });

  it("keeps two changes made at once, every other line as it was, and what nobody can read, and says so when nothing was saved", async () => {
    const folder = join(project, ".nightshift", "plans", "alpha");
        const before = ["# Punch List — Alpha", "", "## Items", "", "- [ ] **One.** <!-- id: aa11 -->", "  - Candidates: 2, all at once", "    <!-- the second tries the simple way -->", "    - claude", "  - Judge: claude model opus; the fast one; claude model sonnet", "  - Judging: majority vote", ""].join("\r\n");
    await writeList(folder, before);
    const at = `/api/projects/${projectId}/plans/alpha/edits`;
    const edits = [
      { op: "agent", at: "judge", item: "aa11", entry: 1, was: { host: "claude", model: "opus" }, to: { host: "codex" } },
      { op: "agent", at: "judge", item: "aa11", entry: 3, was: { host: "claude", model: "sonnet" }, to: null },
      { op: "competition", item: "aa11", pace: "sequential" },
    ];
    const answers = await Promise.all(edits.map((edit) => call("POST", at, edit)));
    expect(answers.map((answer) => answer.status)).toEqual([200, 200, 200]);
    const after = before.replace("claude model opus; the fast one; claude model sonnet", "codex; the fast one").replace("all at once", "one after the other");
    expect(await readList(folder)).toBe(after);

    // Somebody else changed that Judge since it was read.
    const late = await call("POST", at, edits[0]);
    expect([late.status, ((await late.json()) as { error: string }).error]).toEqual([409, ERROR_CODES.planChanged]);
    // Nobody may add a file where the item is, so its new text cannot be written.
    const [item = ""] = await itemFiles(folder);
    const open = await shut(dirname(item));
    try {
      const unsaved = await call("POST", at, { op: "competition", item: "aa11", pace: "together" });
      expect(await unsaved.json()).toEqual({ error: ERROR_CODES.planNotSaved });
    } finally {
      await open();
    }
    expect(await readList(folder)).toBe(after);
  });

  it("reads the fixture plans, the open decision and the shipped contract", async () => {
    const plans = (await (await call("GET", `/api/projects/${harborId}/plans`)).json()) as { plans: Plan[] };
    expect(plans.plans.map((plan) => plan.key)).toEqual(["label-the-folders", "retry-a-failed-export"]);
    expect(plans.plans[0]?.items.map((item) => item.id)).toEqual(["f1nm", "s2kp"]);
    expect(plans.plans[0]?.record).toContain("Mina Chen");
    const one = (await (await call("GET", `/api/projects/${harborId}/plans/label-the-folders`)).json()) as { plan: Plan };
    expect(one.plan.contract.includes("## Items")).toBe(false);
    const decisions = (await (await call("GET", `/api/projects/${harborId}/decisions`)).json()) as { decisions: Decision[] };
    expect(decisions.decisions.filter((decision) => decision.state === "open" && !decision.notice).map((decision) => decision.id)).toEqual(["k7qm"]);
    expect(decisions.decisions.find((decision) => decision.id === "k7qm")?.receipt).toBe("archive/export-notes/receipts/02-keep-the-column-heading-n2co.md");
    const workers = (await (await call("GET", `/api/projects/${harborId}/agent-defaults`)).json()) as { agents: AgentDefaults };
    expect(workers.agents.builder).toEqual({ host: "", connection: "", model: "", effort: "" });
    const templates = (await (await call("GET", `/api/projects/${harborId}/contract-templates`)).json()) as TemplatesResponse;
    expect(templates.contracts.map((entry) => [entry.key, entry.inUse])).toEqual([["recommended", true]]);
    expect(templates.contracts[0]?.text.startsWith("## What done means")).toBe(true);
    expect(templates.contracts[0]?.text).not.toContain("When to use");
    expect(templates.items.map((entry) => entry.key)).toEqual(["recommended"]);
    const missing = await call("GET", `/api/projects/${harborId}/plans/no-such-plan`);
    expect(missing.status).toBe(404);
    expect(await missing.json()).toEqual({ error: ERROR_CODES.notFound, detail: expect.stringContaining("no-such-plan") as string });
  });

  it("changes a plan, a decision and who does the work the way ns does", async () => {
    const role = { role: "builder", host: "cursor", model: "grok-4.7", effort: "xhigh" };
    const posted = await call("POST", `/api/projects/${projectId}/agent-defaults`, role);
    expect(posted.status).toBe(200);
    await ns("agents", direct, ["--role", "builder", "--host", "cursor", "--model", "grok-4.7", "--effort", "xhigh"]);
    expect(await readFile(join(project, ".nightshift/rules.json"), "utf8")).toBe(await readFile(join(direct, ".nightshift/rules.json"), "utf8"));

    const created = await call("POST", `/api/projects/${projectId}/plans`, { name: "Gamma" });
    expect(created.status).toBe(200);
    await ns("plan-new", direct, ["--name", "Gamma"]);
    expect(await readList(join(project, ".nightshift/plans/gamma"))).toBe(
      await readList(join(direct, ".nightshift/plans/gamma")),
    );

    const assigned = await call("POST", `/api/projects/${projectId}/plans/alpha/items/aa11/assignment`, {
      builder: { host: "cursor", model: "grok-4.7", effort: "xhigh" },
      review: "none",
      fallback: [{ host: "claude" }, { host: "cursor", model: "gpt-5.6-sol", effort: "xhigh" }],
    });
    expect(assigned.status).toBe(200);
    await ns("agents", direct, [
      "--plan",
      "Alpha",
      "--item",
      "aa11",
      "--builder",
      "cursor model grok-4.7 effort xhigh",
      "--review",
      "none",
      "--fallback",
      "claude; cursor model gpt-5.6-sol effort xhigh",
    ]);
    expect(await readList(join(project, ".nightshift/plans/alpha"))).toBe(
      await readList(join(direct, ".nightshift/plans/alpha")),
    );

    const answered = await call("POST", `/api/projects/${projectId}/decisions/k7qm`, { answer: "approve", by: "Mina Chen", note: "keep it" });
    expect(answered.status).toBe(200);
    await ns("decide", direct, ["k7qm", "approve", "--by", "Mina Chen", "--note", "keep it"]);
    const decisionPath = ".nightshift/inbox/decisions/keep-the-name-k7qm.md";
    expect(normalize(await readFile(join(project, decisionPath), "utf8"))).toBe(normalize(await readFile(join(direct, decisionPath), "utf8")));

  });

  it("starts a plan on the contract picked, and keeps how its shift works beside it, never in its text, as ns does", async () => {
    const strict = "# Strict — every item reviewed\n\n## When to use\n\nShifts that ship.\n\n## Reviews\n\n- Review each item before its tick.\n";
    for (const folder of [project, direct]) {
      const own = join(folder, ".nightshift/catalogs/plan-contracts/strict.md");
      await mkdir(dirname(own), { recursive: true });
      await writeFile(own, strict);
    }
    const templates = (await (await call("GET", `/api/projects/${projectId}/contract-templates`)).json()) as TemplatesResponse;
    expect(templates.contracts.map((entry) => [entry.key, entry.inUse])).toEqual([["recommended", true], ["strict", false]]);
    expect(templates.contracts[1]?.text).toBe("## Reviews\n\n- Review each item before its tick.\n");

    expect((await call("POST", `/api/projects/${projectId}/plans`, { name: "Delta", contract: "strict" })).status).toBe(200);
    await ns("plan-new", direct, ["--name", "Delta", "--contract", "strict"]);
    const list = ".nightshift/plans/delta";
    const rules = ".nightshift/plans/delta/rules.json";
    const text = await readList(join(project, list));
    expect(text).toContain("## Reviews\n\n- Review each item before its tick.\n\n## Items");
    expect(text).not.toContain("What done means");
    expect(text).toBe(await readList(join(direct, list)));
    expect(JSON.parse(await readFile(join(project, rules), "utf8"))).toEqual({ plan: { contract: "strict", itemTemplate: "recommended" } });
    const unknown = await call("POST", `/api/projects/${projectId}/plans`, { name: "Epsilon", contract: "lenient" });
    expect(unknown.status).toBe(409);
    expect(await unknown.text()).toContain("recommended, strict");

    const edits = `/api/projects/${projectId}/plans/delta/edits`;
    expect((await call("POST", edits, { op: "shift", checks: { kind: "items", count: 3 } })).status).toBe(200);
    expect((await call("POST", edits, { op: "shift", questions: { ask: true, minutes: 15, onTimeout: "defer" }, hours: 5 })).status).toBe(200);
    await ns("plan-settings", direct, ["--plan", "Delta", "--checks", "after every 3 items", "--questions", "ask, wait 15 minutes, then leave it open and go on", "--length", "5 hours"]);
    expect(await readList(join(project, list))).toBe(text);
    expect(JSON.parse(await readFile(join(project, rules), "utf8"))).toEqual({
      plan: { contract: "strict", itemTemplate: "recommended" },
      shift: { verificationProfile: "custom", verificationEvery: "3 items", hours: 5 },
      askOwner: { mode: "ask", waitMinutes: 15, onTimeout: "defer" },
    });
    expect(await readFile(join(project, rules), "utf8")).toBe(await readFile(join(direct, rules), "utf8"));
    const { plan } = (await (await call("GET", `/api/projects/${projectId}/plans/delta`)).json()) as { plan: Plan };
    expect(plan.shift).toEqual({
      bugs: { value: true, source: "built-in" },
      checks: { value: { kind: "items", count: 3 }, source: "plan" },
      questions: { value: { ask: true, minutes: 15, onTimeout: "defer" }, source: "plan" },
      hours: { value: 5, source: "plan" },
      commit: { value: true, source: "built-in" },
      push: { value: false, source: "built-in" },
    });

    // A setting of the plan starts from the project's; one of its own holds for it alone and says it differs.
    const settingsOf = async (query: string) => {
      const answer = await call("GET", `/api/projects/${projectId}/settings${query}`);
      expect(answer.status).toBe(200);
      const { settings } = (await answer.json()) as RuleSettingsResponse;
      return (name: string) => settings.find((setting) => setting.name === name);
    };
    expect((await call("POST", edits, { op: "shift", commit: false })).status).toBe(200);
    const ofPlan = await settingsOf("?plan=delta");
    expect(ofPlan("shift.commit")).toMatchObject({ kind: "switch", value: false, source: "own", project: null, builtIn: true, differs: true });
    expect(ofPlan("shift.push")).toMatchObject({ value: false, source: "built-in", differs: false });
    expect(ofPlan("plan.contract")).toBeUndefined();
    const projectSettings = `/api/projects/${projectId}/settings`;
    expect((await call("POST", projectSettings, { name: "shift.push", value: true })).status).toBe(200);
    expect((await settingsOf("?plan=delta"))("shift.push")).toMatchObject({ value: true, source: "project" });
    expect((await settingsOf(""))("shift.push")).toMatchObject({ value: true, source: "project", builtIn: false });
    expect((await call("POST", `${projectSettings}?plan=delta`, { name: "shift.commit", reset: true })).status).toBe(200);
    expect((await settingsOf("?plan=delta"))("shift.commit")).toMatchObject({ value: true, source: "built-in", differs: false });
    expect((await call("POST", `${projectSettings}?plan=delta`, { name: "shift.isolation", value: "sideways" })).status).toBe(409);
    expect((await call("POST", projectSettings, { name: "shift.push", reset: true })).status).toBe(200);

    // What has no effect for one plan is not offered there, and setting it there says where it belongs.
    expect((await settingsOf(""))("catalogs.gates.paths")).toMatchObject({ kind: "paths", path: "folder", ordered: true, value: [] });
    expect(ofPlan("catalogs.gates.paths")).toBeUndefined();
    const elsewhere = await call("POST", `${projectSettings}?plan=delta`, { name: "catalogs.gates.paths", value: ["gates"] });
    expect(elsewhere.status).toBe(409);
    expect(await elsewhere.text()).toContain("for the project");

    // An agent is given with its model and effort together, and a list names the entry it refuses.
    const seat = { host: "claude", model: "opus", effort: "" };
    expect((await call("POST", `${projectSettings}?plan=delta`, { name: "agents.builder", value: seat })).status).toBe(200);
    expect((await settingsOf("?plan=delta"))("agents.builder")).toMatchObject({ kind: "seat", value: seat, source: "own" });
    const copied = await call("POST", `${projectSettings}?plan=delta`, { name: "shift.copyIn", value: [".env", "../secret"] });
    expect(copied.status).toBe(409);
    expect(await copied.text()).toContain("entry 2");

    // A setting that depends on another says so, and counts once that choice is made.
    expect((await settingsOf("?plan=delta"))("receipts.progressTokens")).toMatchObject({ counts: false, needs: [{ name: "receipts.progressMode", values: ["tokens", "either"], except: false }] });
    expect((await call("POST", `${projectSettings}?plan=delta`, { name: "receipts.progressMode", value: "either" })).status).toBe(200);
    expect((await settingsOf("?plan=delta"))("receipts.progressTokens")).toMatchObject({ counts: true });
    for (const name of ["agents.builder", "receipts.progressMode"]) {
      expect((await call("POST", `${projectSettings}?plan=delta`, { name, reset: true })).status).toBe(200);
    }

    // A plan written earlier says them in lines of its own: they are read, and leave its text once it is changed.
    const alpha = join(project, ".nightshift/plans/alpha");
    const older = ALPHA.replace("## Items", "## Shift\n\n- Checks: never\n- Length: 2 hours\n\n## Items");
    await writeList(alpha, older);
    const before = (await (await call("GET", `/api/projects/${projectId}/plans/alpha`)).json()) as { plan: Plan };
    expect(before.plan.shift?.hours).toEqual({ value: 2, source: "plan" });
    expect((await call("POST", `/api/projects/${projectId}/plans/alpha/edits`, { op: "shift", hours: 4 })).status).toBe(200);
    expect(await readList(alpha)).toBe(ALPHA);
    expect(JSON.parse(await readFile(join(project, ".nightshift/plans/alpha/rules.json"), "utf8"))).toEqual({ shift: { verificationProfile: "fast", verificationEvery: "", hours: 4 } });
  });

  it("shows a worker's tools for the agents that can choose them, and names the agents that cannot", async () => {
    const answer = (await (await call("GET", `/api/projects/${projectId}/settings`)).json()) as RuleSettingsResponse;
    const setting = (name: string) => answer.settings.find((candidate) => candidate.name === name);
    for (const host of ["claude", "codex"]) {
      expect(setting(`agents.toolSelection.${host}.enabled`)).toMatchObject({ kind: "switch", value: false, builtIn: false });
      expect(setting(`agents.toolSelection.${host}.tools`)).toMatchObject({ builtIn: [], needs: [], counts: true });
    }
    expect(setting("agents.toolSelection.claude.tools")).toMatchObject({ kind: "words" });
    expect(setting("agents.toolSelection.codex.tools")).toMatchObject({
      kind: "picks",
      choices: ["web_search", "view_image", "subagents", "update_plan", "request_user_input", "apps", "image_generation", "goals", "sleep_tool", "tool_suggest"],
    });
    expect(setting("agents.toolSelection.cursor.enabled")).toBeUndefined();
    expect(answer.hostsWithoutToolSelection).toEqual(["Antigravity", "Cursor"]);
  });

  it("names the folder each setting's paths start from", async () => {
    // The project's one repository sits in a folder of it.
    await removeFolder(join(project, ".git"));
    const code = join(project, "code");
    await mkdir(code);
    await run("git", ["init", "-q"], { cwd: code });
    const path = `/api/projects/${projectId}/settings`;
    const { settings } = (await (await call("GET", path)).json()) as RuleSettingsResponse;
    const from = (name: string) => settings.find((setting) => setting.name === name)?.pathFrom;
    const records = join(project, ".nightshift");
    for (const [name, folder] of [["shift.copyIn", code], ["archive.root", records], ["handoff.templatePath", project]] as const) {
      expect(await realpath(from(name) ?? ""), name).toBe(await realpath(folder));
    }
    expect(from("shift.push")).toBeNull();
  });

  it("refuses a folder to file in and a file of history rules that would be passed over", async () => {
    const set = (name: string, value: string) => call("POST", `/api/projects/${projectId}/settings`, { name, value });
    // Archive could file no shift there, and the history would be kept by the built-in rules.
    for (const [name, value] of [["archive.root", join(root, "filed")], ["archive.root", "shifts"], ["archive.historyTemplatePath", join(root, "keep.md")]] as const) {
      const refused = await set(name, value);
      expect(refused.status, value).toBe(409);
      expect(await refused.text(), value).toContain("inside");
    }
    expect((await set("archive.root", "filed")).status).toBe(200);
  });

  it("offers an agent the project added to the roles it can take, and not one whose program is not here", async () => {
    const path = `/api/projects/${projectId}/settings`;
    const agents = { helper: { command: "git {prompt} {workdir}" }, away: { command: "no-such-program {prompt} {workdir}" } };
    expect((await call("POST", path, { name: "agents.custom", value: JSON.stringify(agents) })).status).toBe(200);
    const { settings } = (await (await call("GET", path)).json()) as RuleSettingsResponse;
    const offered = (name: string) => settings.find((setting) => setting.name === name)?.choices;
    for (const name of ["agents.builder", "agents.builder.fallback", "agents.reviewer"]) expect(offered(name), name).toEqual(["helper"]);
    expect(offered("agents.coordinator")).toEqual([]);
    const defaults = (await (await call("GET", `/api/projects/${projectId}/agent-defaults`)).json()) as AgentDefaultsResponse;
    expect(defaults.added).toEqual(["helper"]);
  });

  it("reads every plain way of saying how an item is checked, after a save and a reopen, without asking for one", async () => {
    const path = `/api/projects/${projectId}/plans/alpha`;
    const folder = join(project, ".nightshift/plans/alpha");
    const quiet = ((await (await call("GET", path)).json()) as { plan: Plan }).plan;
    expect(quiet.lacks).toEqual([]);
    const rules = join(project, ".nightshift/rules.json");
    const said = JSON.parse(await readFile(rules, "utf8")) as Record<string, unknown>;
    await writeFile(rules, `${JSON.stringify({ ...said, planWarnings: { noGates: "on", noEvidence: "on" } }, null, 2)}\n`);
    const checks = async () => {
      const { plan } = (await (await call("GET", path)).json()) as { plan: Plan };
      expect(plan.lacks.map((lack) => lack.kind)).toEqual([PLAN_LACKS.gates, PLAN_LACKS.evidence]);
      return plan.items.map((item) => item.verify);
    };
    await writeList(folder, ALPHA.replace("- Verify: stays", "- Verify by reading it twice").replace("- Verify: the move", "- Verify the move."));
    expect(await checks()).toEqual(["by reading it twice", null]);
    const save = async (verify: string) => {
      const { plan } = (await (await call("GET", path)).json()) as { plan: Plan };
      expect((await call("POST", `${path}/edits`, { op: "change", item: "bb22", verify, revision: plan.items[1]?.revision })).status).toBe(200);
      return checks();
    };
    expect(await save("by looking at the pier")).toEqual(["by reading it twice", "by looking at the pier"]);
    expect(await save("the pier is in place")).toEqual(["by reading it twice", "the pier is in place"]);
    expect(await readList(folder)).toBe(ALPHA.replace("- Verify: stays", "- Verify by reading it twice").replace("- Verify: the move", "- Verify the move.\n  - Verify: the pier is in place"));
  });

  it("keeps the files and the budget of an item and what the Coordinator does, shows ones written by hand, and refuses what cannot be read", async () => {
    const path = `/api/projects/${projectId}/plans/alpha`;
    const read = async () => ((await (await call("GET", path)).json()) as { plan: Plan }).plan;
    const edit = (body: PlanEdit) => call("POST", `${path}/edits`, body);
    const held = async () => {
      const { items, team } = await read();
      const item = items.find((each) => each.id === "aa11");
      return [item?.touches, item?.budget, team.onlyDirects];
    };
    expect(await held()).toEqual([null, null, false]);
    expect((await edit({ op: "change", item: "aa11", touches: "src/lamp.ts, docs/", budget: "soft 30m, hard 45m" })).status).toBe(200);
    expect((await edit({ op: "team", onlyDirects: true })).status).toBe(200);
    expect(await held()).toEqual(["src/lamp.ts, docs/", "soft 30m, hard 45m", true]);
    const list = join(project, ".nightshift/plans/alpha");
    const written = await readList(list);
    expect(written).toContain("- Touches: `src/lamp.ts`, `docs/`");
    expect(written).toContain("- Budget: soft 30m, hard 45m");
    expect(written).toContain("- Coordinator: directs only");
    for (const wrong of [{ touches: "the lamp" }, { budget: "about an hour" }]) {
      expect((await edit({ op: "change", item: "aa11", ...wrong })).status).toBe(409);
    }
    expect(await held()).toEqual(["src/lamp.ts, docs/", "soft 30m, hard 45m", true]);
    expect((await edit({ op: "change", item: "aa11", touches: "", budget: "" })).status).toBe(200);
    expect((await edit({ op: "team", onlyDirects: false })).status).toBe(200);
    expect(await held()).toEqual([null, null, false]);
  });

  it("reads and writes an item's limits, receipt, priority and what shows it, and leaves every other line", async () => {
    const path = `/api/projects/${projectId}/plans/alpha`;
    const folder = join(project, ".nightshift/plans/alpha");
    const before = await readList(folder);
    const read = async () => ((await (await call("GET", path)).json()) as { plan: Plan }).plan;
    const edit = (body: PlanEdit) => call("POST", `${path}/edits`, body);
    const item = async () => (await read()).items.find((each) => each.id === "aa11");
    expect((await item())?.limits).toBeNull();
    expect((await item())?.receipt).toBeNull();
    expect((await item())?.shows).toBeNull();
    expect((await edit({
      op: "change",
      item: "aa11",
      limits: { soft: { seconds: 91, tokens: 1501 }, hard: { seconds: 3661, tokens: null } },
      shows: { kinds: ["product/ui/screenshots"], words: "the lamp" },
      receipt: "item",
      priority: "high",
    })).status).toBe(200);
    const held = await item();
    expect(held?.limits).toEqual({ soft: { seconds: 91, tokens: 1501 }, hard: { seconds: 3661, tokens: null } });
    expect(held?.shows).toEqual({ kinds: ["product/ui/screenshots"], words: "the lamp" });
    expect(held?.receipt).toBe("item");
    expect(held?.priority).toBe("high");
    const written = await readList(folder);
    expect(written).toContain("- Verify: stays");
    expect(written.replace(/ {2}- (Budget|Evidence|Receipt|Priority):[^\n]*\n/g, "")).toBe(before);
    expect((await edit({ op: "change", item: "aa11", budget: "soft 30m", limits: { soft: { seconds: 60, tokens: null }, hard: { seconds: null, tokens: null } } })).status).toBe(409);
    expect((await edit({ op: "change", item: "aa11", evidence: "a picture", shows: { kinds: [], words: "a picture" } })).status).toBe(409);
    expect((await edit({ op: "change", item: "aa11", receipt: "no-such-receipt" })).status).toBe(409);
    expect((await edit({ op: "change", item: "aa11", priority: "no-such-priority" })).status).toBe(409);
    expect((await edit({ op: "change", item: "aa11", shows: { kinds: ["no-such-kind"], words: "" } })).status).toBe(409);
    expect((await edit({ op: "change", item: "aa11", limits: { soft: { seconds: 0, tokens: null }, hard: { seconds: null, tokens: null } } })).status).toBe(409);
    expect((await edit({ op: "change", item: "aa11", limits: { soft: { seconds: -1, tokens: null }, hard: { seconds: null, tokens: null } } })).status).toBe(409);
    expect((await edit({ op: "change", item: "aa11", limits: { soft: { seconds: 120, tokens: null }, hard: { seconds: 60, tokens: null } } })).status).toBe(409);
    expect((await edit({ op: "change", item: "aa11", limits: null, shows: null, receipt: "", priority: "" })).status).toBe(200);
    expect(await readList(folder)).toBe(before);
    await writeList(folder, ALPHA.replace("  - Verify: stays", "  - Verify: stays\n  - Budget: about an hour\n  - Evidence: the lamp kind: product/ui/screenshots\n  - Receipt: item\n  - Priority: high"));
    const hand = await item();
    expect(hand?.limits).toMatchObject({ unread: { words: "about an hour" } });
    expect(hand?.shows).toEqual({ kinds: ["product/ui/screenshots"], words: "the lamp" });
    expect(hand?.receipt).toBe("item");
    expect(hand?.priority).toBe("high");
    await writeList(folder, ALPHA.replace("  - Verify: stays", "  - Verify: stays\n  - Evidence: kind: leftover-kind"));
    expect((await edit({ op: "change", item: "aa11", shows: { kinds: ["leftover-kind"], words: "" } })).status).toBe(200);
    expect((await edit({ op: "change", item: "aa11", shows: { kinds: ["leftover-kind", "no-such-kind"], words: "" } })).status).toBe(409);
  });

  it("keeps handwritten evidence when kinds are picked, saved, reopened and taken out", async () => {
    const path = `/api/projects/${projectId}/plans/alpha`;
    const folder = join(project, ".nightshift/plans/alpha");
    const read = async () => ((await (await call("GET", path)).json()) as { plan: Plan }).plan;
    const edit = (body: PlanEdit) => call("POST", `${path}/edits`, body);
    const item = async () => (await read()).items.find((each) => each.id === "aa11");
    const evidenceLine = async () => {
      const files = await itemFiles(folder);
      for (const file of files) {
        const text = await readFile(file, "utf8");
        if (text.includes("id: aa11")) return text.split("\n").find((line) => line.startsWith("- Evidence:")) ?? "";
      }
      throw new Error("the item file is there");
    };
    const shots = "product/ui/screenshots";
    const visual = "product/ui/visual-change";
    expect((await edit({ op: "change", item: "aa11", shows: { kinds: [shots, visual], words: "" } })).status).toBe(200);
    expect((await item())?.shows).toEqual({ kinds: [shots, visual], words: "" });
    expect((await edit({ op: "change", item: "aa11", shows: { kinds: [shots], words: "" } })).status).toBe(200);
    expect((await item())?.shows).toEqual({ kinds: [shots], words: "" });
    const handwritten = "see  the  lamp";
    await writeList(folder, ALPHA.replace("  - Verify: stays", `  - Verify: stays\n  - Evidence: ${handwritten}`));
    expect(await evidenceLine()).toBe(`- Evidence: ${handwritten}`);
    expect((await item())?.shows).toEqual({ kinds: [], words: handwritten });
    expect((await edit({ op: "change", item: "aa11" })).status).toBe(200);
    expect(await evidenceLine()).toBe(`- Evidence: ${handwritten}`);
    expect((await edit({ op: "change", item: "aa11", shows: { kinds: [], words: handwritten } })).status).toBe(200);
    expect(await evidenceLine()).toBe(`- Evidence: ${handwritten}`);
    expect((await edit({ op: "change", item: "aa11", shows: { kinds: [shots], words: handwritten } })).status).toBe(200);
    expect((await item())?.shows).toEqual({ kinds: [shots], words: handwritten });
    expect(await evidenceLine()).toBe(`- Evidence: ${handwritten} kind: ${shots}`);
    const beside = `${handwritten} kind: ${shots}`;
    await writeList(folder, ALPHA.replace("  - Verify: stays", `  - Verify: stays\n  - Evidence: ${beside}`));
    expect(await evidenceLine()).toBe(`- Evidence: ${beside}`);
    expect((await item())?.shows).toEqual({ kinds: [shots], words: handwritten });
    expect((await edit({ op: "change", item: "aa11" })).status).toBe(200);
    expect(await evidenceLine()).toBe(`- Evidence: ${beside}`);
    expect((await edit({ op: "change", item: "aa11", shows: { kinds: [shots], words: handwritten } })).status).toBe(200);
    expect(await evidenceLine()).toBe(`- Evidence: ${beside}`);
    expect((await edit({ op: "change", item: "aa11", shows: { kinds: [shots, visual], words: handwritten } })).status).toBe(200);
    expect(await evidenceLine()).toBe(`- Evidence: ${handwritten} kind: ${shots} kind: ${visual}`);
    expect((await edit({ op: "change", item: "aa11", shows: { kinds: [visual], words: handwritten } })).status).toBe(200);
    expect((await item())?.shows).toEqual({ kinds: [visual], words: handwritten });
    expect(await evidenceLine()).toBe(`- Evidence: ${handwritten} kind: ${visual}`);
  });

  it("offers the parts the plan item template in use lists, and the owner's own template replaces the shipped one", async () => {
    const path = `/api/projects/${projectId}/plans/alpha`;
    const fields = async () => (((await (await call("GET", path)).json()) as { plan: Plan }).plan.itemFields);
    expect(await fields()).toEqual([]);
    const own = join(project, ".nightshift/catalogs/plan-items/recommended.md");
    await mkdir(dirname(own), { recursive: true });
    await writeFile(own, "# Ours\n\n## Parts\n\n- **Title** — the line.\n- **What to build** — the words.\n- **Verify** — the commands.\n- **Commit** — the subject.\n");
    expect(await fields()).toEqual(["verify", "commit"]);
  });

  it("keeps the files a suggestion names on an item that another worker is chosen for", async () => {
    const work = `/api/projects/${projectId}/plans/alpha/work`;
    const suggested = await call("POST", work, { op: "suggest", items: [{ item: "aa11", seat: { host: "claude" }, why: "It is short.", files: ["src/tide.ts"] }] });
    expect(suggested.status).toBe(200);
    expect((await call("POST", `/api/projects/${projectId}/plans/alpha/items/aa11/assignment`, { builder: { host: "codex" } })).status).toBe(200);
    const { work: now } = (await (await call("GET", work)).json()) as { work: { order: { items: { number: number; files: string[] }[] }; suggestions: unknown[] } };
    expect(now.order.items.find((item) => item.number === 1)?.files).toEqual(["src/tide.ts"]);
    expect(now.suggestions).toEqual([]);
    expect(await readList(join(project, ".nightshift/plans/alpha"))).toContain("Builder: codex");
  });

  it("offers a profile's plan sections, and a plan made with its skills writes them on Main", async () => {
    const catalogs = join(project, ".nightshift/catalogs/profiles");
    await mkdir(catalogs, { recursive: true });
    await writeFile(join(catalogs, "night.md"), "# Night\n\nReceipt: item\nSudo: deny\n");
    await writeFile(join(catalogs, "tools.md"), "# Tools\n\nSkills: with personal/charts\nBrainstorming: none\nEvidence: lines, check report\nReview: after evidence\n");
    const templates = (await (await call("GET", `/api/projects/${projectId}/contract-templates`)).json()) as TemplatesResponse;
    const night = templates.profiles.find((entry) => entry.key === "night");
    const tools = templates.profiles.find((entry) => entry.key === "tools");
    expect(night).toMatchObject({ forPlan: false, skills: [], brainstorming: null, evidence: null, review: null });
    expect(tools).toMatchObject({
      forPlan: true,
      skills: [{ source: "personal", key: "charts" }],
      brainstorming: "none",
      evidence: "lines, check report",
      review: "after evidence",
    });
    expect((await call("POST", `/api/projects/${projectId}/plans`, { name: "Tools", profile: "tools" })).status).toBe(200);
    const mainOf = async (key: string): Promise<unknown> => JSON.parse(await readFile(join(project, `.nightshift/plans/${key}/rules.json`), "utf8"));
    expect(await mainOf("tools")).toMatchObject({ team: { Main: "with personal/charts" } });
    expect((await call("POST", `/api/projects/${projectId}/plans`, { name: "More", profile: "tools", skills: [{ source: "house", key: "tidy" }] })).status).toBe(200);
    expect(await mainOf("more")).toMatchObject({ team: { Main: "with personal/charts with house/tidy" } });
  });

  it("asks Start for a profile when the plan has none, and previews what a choice would change", async () => {
    const catalogs = join(project, ".nightshift/catalogs/profiles");
    await mkdir(catalogs, { recursive: true });
    await writeFile(join(catalogs, "shut.md"), "# Shut\n\nChecks run: once, at the end\nContainers: deny\n");
    expect((await call("POST", `/api/projects/${projectId}/plans`, { name: "Bare" })).status).toBe(200);
    const asked = (await (await call("GET", `/api/projects/${projectId}/plans/bare/start-options`)).json()) as StartOptions;
    expect(asked.asksProfile).toBe(true);
    expect(asked.profile).toBeNull();
    expect(asked.profiles.some((entry) => entry.key === "shut")).toBe(true);
    expect((await call("POST", `/api/projects/${projectId}/plans`, { name: "Held", profile: "shut" })).status).toBe(200);
    const held = (await (await call("GET", `/api/projects/${projectId}/plans/held/start-options`)).json()) as StartOptions;
    expect(held.asksProfile).toBe(false);
    expect(held.profile).toEqual({ key: "shut", title: "Shut" });
    await writeFile(join(project, ".nightshift/plans/bare/rules.json"), `${JSON.stringify({ shift: { verificationProfile: "fast" } })}\n`);
    const settings = (await (await call("GET", `/api/projects/${projectId}/settings?plan=bare&profile=shut`)).json()) as RuleSettingsResponse;
    const containers = settings.settings.find((row) => row.name === "elevation.containers.policy");
    const checks = settings.settings.find((row) => row.name === "shift.verificationProfile");
    expect(containers).toMatchObject({ value: "deny", source: "profile" });
    expect(checks).toMatchObject({ value: "fast", source: "own" });
    const may = (await (await call("GET", `/api/projects/${projectId}/permissions?plan=bare&profile=shut`)).json()) as PermissionsResponse;
    expect(may.permissions.find((row) => row.category === "containers")).toMatchObject({ allowed: false, by: "profile" });
    expect(await readFile(join(project, ".nightshift/plans/bare/rules.json"), "utf8")).toContain("fast");
    expect((await call("GET", `/api/projects/${projectId}/plans/bare/profile`)).ok).toBe(true);
    expect(((await (await call("GET", `/api/projects/${projectId}/plans/bare/profile`)).json()) as HeldProfileAnswer).profile).toBeNull();
  });

  it("refuses a bad request, an unknown project and a default while a shift is armed", async () => {
    expect((await call("POST", `/api/projects/${projectId}/agent-defaults`, {})).status).toBe(400);
    expect((await call("GET", `/api/projects/no-such-project/plans`)).status).toBe(404);
    await mkdir(join(project, ".nightshift/shifts/live/runtime"), { recursive: true });
    await writeFile(join(project, ".nightshift/shifts/live/runtime/.shift-armed"), "");
    const before = await readFile(join(project, ".nightshift/rules.json"), "utf8");
    const refused = await call("POST", `/api/projects/${projectId}/agent-defaults`, { role: "builder", host: "cursor" });
    expect(refused.status).toBe(409);
    expect(await refused.json()).toEqual({ error: ERROR_CODES.nsRefused });
    expect(await readFile(join(project, ".nightshift/rules.json"), "utf8")).toBe(before);
  });
});
