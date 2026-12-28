import { execFile } from "node:child_process";
import { access, mkdir, readFile, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { promisify } from "node:util";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { HEALTH_AREAS, HEALTH_LEVELS, HEALTH_PATHS, HEALTH_STATES, REPAIR_OUTCOMES } from "../contracts/health.js";
import type { HealthFinding, HealthResponse, HealthWords, ProjectHealth, RepairResponse } from "../contracts/health.js";
import { PROJECT_PATHS, PROJECT_STATES } from "../contracts/projects.js";
import type { SetupResponse } from "../contracts/projects.js";
import { HISTORY_RULES_ACTIONS, HISTORY_RULES_SOURCES, type HistoryRulesResponse, LINE_SIDES, TEMPLATE_PATHS, TEMPLATE_STANDINGS } from "../contracts/templates.js";
import { call, pluginRoot, projectIdOf, registerProjects, removeFolder, startServer, systemPath, temporaryFolder, type RunningServer } from "./support/server.js";
import { writeList } from "./support/lists.js";

const run = promisify(execFile);
const exists = (path: string): Promise<boolean> => access(path).then(() => true, () => false);

/** The app's English words for Doctor's sentences, by where each is said. */
const WORDS = (JSON.parse(await readFile(new URL("../ui/src/locales/en/health.json", import.meta.url), "utf8")) as { doctor: Record<"found" | "advice", Record<string, unknown>> }).doctor;
const worded = (place: "found" | "advice", words: HealthWords): boolean =>
  typeof words.key.split(".").reduce<unknown>((node, part) => (typeof node === "object" && node !== null ? (node as Record<string, unknown>)[part] : undefined), WORDS[place]) === "string";

const DONE = "# Punch List — night\n\n## Shift contract\n\nWork it.\n\n## Items\n\n- [x] **1. One.** <!-- id: aa11 -->\n";

describe("the projects' health over HTTP", () => {
  let root: string;
  let app: RunningServer;
  let ended: string;
  let bare: string;

  const send = (path: string, body?: unknown) =>
    call(app, path, body);
  const findingsOf = (health: ProjectHealth): HealthFinding[] => health.reports.flatMap((report) => report.findings);

  beforeEach(async () => {
    root = await temporaryFolder("nightshift-health-");
    // A run that has ended, whose archive was started and cut short before any record moved.
    ended = join(root, "ended");
    const state = join(ended, ".nightshift");
    await mkdir(join(state, "shifts/night/runtime"), { recursive: true });
    await mkdir(join(state, "shifts/night/receipts"), { recursive: true });
    await mkdir(join(state, "runtime"), { recursive: true });
    await writeFile(join(state, "state-version"), "5\n");
    await writeFile(join(state, "rules.json"), await readFile(join(pluginRoot, "config/nightshift-rules-template.json")));
    await writeList(join(state, "shifts/night"), DONE);
    await writeFile(join(state, "shifts/night/receipts/01-one-aa11.md"), "# 1. One\n\nDone.\n");
    await writeFile(join(state, "shifts/night/runtime/.ended"), "shiftId=abcdef0123456789\nshiftName=night\n");
    await writeFile(join(state, "runtime/filing-night.journal"), "run=night\nshift=abcdef0123456789\ndest=archive/2026-12-12-night\ndate=2026-12-12\ncarry=false\nstarted=2026-12-12 09:00 (UTC+04:00)\n");
    // A folder on the list that holds no Nightshift state yet.
    bare = join(root, "bare");
    await mkdir(bare, { recursive: true });
    const config = await registerProjects(root, [ended, bare]);
    // No agent's CLI is on the path, so the report is the project's own.
    app = await startServer({ HOME: root, XDG_CONFIG_HOME: config, NIGHTSHIFT_PLUGIN_ROOT: pluginRoot, PATH: systemPath });
  });

  afterEach(async () => {
    await app.close();
    await removeFolder(root);
  });

  it("reads every project's findings, each on its own, and says which are not set up", async () => {
    const all = (await (await send(HEALTH_PATHS.all)).json()) as HealthResponse;
    expect(all.projects.map((project) => [project.name, project.state])).toEqual([["ended", HEALTH_STATES.read], ["bare", HEALTH_STATES.notSetUp]]);
    const health = all.projects[0];
    if (health === undefined) throw new Error("the first project's health is missing");
    expect(health.reports.map((report) => report.shift)).toEqual(["night"]);
    const findings = findingsOf(health);
    expect(findings.some((finding) => finding.level === HEALTH_LEVELS.works)).toBe(true);
    const cut = findings.find((finding) => finding.text.includes("was started and did not finish"));
    expect(cut).toMatchObject({ level: HEALTH_LEVELS.attention, area: HEALTH_AREAS.records, fix: ["repair", "archive", "--shift", "night"] });
    // The action spells the command as the person's system runs it: through PowerShell on Windows.
    expect(cut?.action).toContain("repair archive --shift night");
    // Beside its English, each sentence carries the key and values the app words it from, in the place the app looks.
    expect(cut?.words).toEqual({ key: "archiveUnfinished", values: { shift: { key: "shiftNamed", values: { shift: "night" } }, path: "archive/2026-12-12-night" } });
    expect(cut?.advice?.key).toBe("archiveUnfinished");
    expect(findings.filter((finding) => !worded("found", finding.words)).map((finding) => finding.words.key)).toEqual([]);
    expect(findings.filter((finding) => finding.advice !== null && !worded("advice", finding.advice)).map((finding) => finding.advice?.key)).toEqual([]);
    // Reading changes nothing.
    expect(await exists(join(ended, ".nightshift/runtime/filing-night.journal"))).toBe(true);
    expect(await exists(join(ended, ".nightshift/shifts/night/receipts/01-one-aa11.md"))).toBe(true);
    const one = (await (await send(`/api/projects/${projectIdOf(ended)}/health`)).json()) as ProjectHealth;
    expect(one.projectId).toBe(health.projectId);
    expect((await send("/api/projects/nobody/health")).status).toBe(404);
  });

  it("runs only a fix the project's own findings name, and shows the findings after it", async () => {
    const path = `/api/projects/${projectIdOf(ended)}/repairs`;
    // A command no finding offers is never run, however harmless it looks.
    for (const fix of [["pages"], ["repair", "archive", "--shift", "other"], ["stop-shift"], []]) {
      expect((await send(path, { fix })).status).toBe(400);
    }
    expect(await exists(join(ended, ".nightshift/runtime/filing-night.journal"))).toBe(true);

    const repaired = await send(path, { fix: ["repair", "archive", "--shift", "night"] });
    expect(repaired.status).toBe(200);
    const body = (await repaired.json()) as RepairResponse;
    expect(body.done).toBe(true);
    expect(body.outcome).toBe(REPAIR_OUTCOMES.done);
    expect(body.said).toContain("ok archive of night is complete");
    // The finding is gone, the note is cleared, and the record is in the archive, once.
    expect(findingsOf(body.health).some((finding) => finding.text.includes("did not finish"))).toBe(false);
    expect(await exists(join(ended, ".nightshift/runtime/filing-night.journal"))).toBe(false);
    expect(await exists(join(ended, ".nightshift/shifts/night"))).toBe(false);
    const filed = await run("find", [join(ended, ".nightshift/archive"), "-path", "*/receipts/01-one-aa11.md"]);
    expect(filed.stdout.trim().split("\n")).toHaveLength(1);
    // The fix is no longer on offer, so it cannot be run a second time.
    expect((await send(path, { fix: ["repair", "archive", "--shift", "night"] })).status).toBe(400);
  });

  it("uses a project's own history rules until they are reset, and says when they cannot be compared by version", async () => {
    const path = TEMPLATE_PATHS.historyRules.replace(":projectId", projectIdOf(ended));
    const rulesOf = async (answer: Response) => ((await answer.json()) as HistoryRulesResponse).rules;
    const before = await rulesOf(await send(path));
    expect(before).toMatchObject({ source: HISTORY_RULES_SOURCES.builtIn, copy: null });
    expect(before.text).toBe(await readFile(join(pluginRoot, "skills/nightshift/references/history/keep-drop.md"), "utf8"));

    const mine = "# Ours\n\n## Keep\n\n- every price we agreed.\n";
    expect((await send(path, { action: HISTORY_RULES_ACTIONS.save, text: " " })).status).toBe(409);
    expect((await send(path, { action: HISTORY_RULES_ACTIONS.reset, text: mine })).status).toBe(400);
    const saved = await rulesOf(await send(path, { action: HISTORY_RULES_ACTIONS.save, text: mine }));
    expect(saved).toMatchObject({ source: HISTORY_RULES_SOURCES.copy, text: mine, copy: { standing: TEMPLATE_STANDINGS.current, goesWithReset: true, difference: expect.arrayContaining([{ side: LINE_SIDES.own, text: "- every price we agreed." }]) as unknown } });

    const added = await rulesOf(await send(path, { action: HISTORY_RULES_ACTIONS.saveExtra, text: "- every supplier we left." }));
    expect(added).toMatchObject({ source: HISTORY_RULES_SOURCES.copy, text: mine, extra: { named: ".nightshift/settings/extra-history-rules.md", text: "- every supplier we left.\n" } });

    // Without its first line the copy no longer says what it was made from: Health says so, and shows the difference.
    const copy = join(ended, ".nightshift/settings/history-rules.md");
    await writeFile(copy, mine);
    const health = (await (await send(`/api/projects/${projectIdOf(ended)}/health`)).json()) as ProjectHealth;
    const found = findingsOf(health).find((finding) => finding.area === HEALTH_AREAS.templates);
    expect(found).toMatchObject({ level: HEALTH_LEVELS.attention, words: { key: "templateUnmarked" } });
    expect(found?.difference).toContainEqual({ side: LINE_SIDES.own, text: "- every price we agreed." });
    const noted = (await (await send(`/api/projects/${projectIdOf(ended)}/repairs`, { fix: found?.fix })).json()) as RepairResponse;
    expect(noted.done).toBe(true);
    expect(findingsOf(noted.health).find((finding) => finding.area === HEALTH_AREAS.templates)?.level).toBe(HEALTH_LEVELS.works);
    expect((await readFile(copy, "utf8")).endsWith(`-->\n${mine}`)).toBe(true);

    expect(await rulesOf(await send(path, { action: HISTORY_RULES_ACTIONS.reset }))).toMatchObject({ source: HISTORY_RULES_SOURCES.builtIn, copy: null, extra: added.extra });
    expect(await exists(copy)).toBe(false);
    expect(await rulesOf(await send(path, { action: HISTORY_RULES_ACTIONS.removeExtra }))).toMatchObject({ source: HISTORY_RULES_SOURCES.builtIn, extra: null });
  });

  it("sets a project up with the choices of the setup screen, once", async () => {
    const projectId = projectIdOf(bare);
    const rules = join(bare, ".nightshift", "rules.json");
    // A choice that is not one is refused before anything is written.
    expect((await send(PROJECT_PATHS.setup, { projectId, hours: -1 })).status).toBe(400);
    expect((await send(PROJECT_PATHS.setup, { projectId, execution: "--project" })).status).toBe(400);
    expect(await exists(join(bare, ".nightshift"))).toBe(false);

    const answer = await send(PROJECT_PATHS.setup, { projectId, mode: "artifact", execution: "review-first", hours: 3 });
    expect(answer.status).toBe(200);
    const body = (await answer.json()) as SetupResponse;
    expect(body.said).toContain("ok setup");
    expect(body.done).toBe(true);
    expect(body.project.state).toBe(PROJECT_STATES.ready);
    expect(await readFile(rules, "utf8")).toContain("review-first");
    // A project that is set up has nothing left to set up.
    expect((await send(PROJECT_PATHS.setup, { projectId })).status).toBe(400);
    expect((await send(PROJECT_PATHS.setup, { projectId: "nobody" })).status).toBe(400);
  });
});
