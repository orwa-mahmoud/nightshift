import { execFile } from "node:child_process";
import { cp, mkdir, mkdtemp, readdir, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { promisify } from "node:util";
import { fileURLToPath } from "node:url";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { AUTH } from "../contracts/api.js";
import type { Plan, StartOptions } from "../contracts/plans.js";
import type { ReceiptDocument, RunDetail, RunsResponse } from "../contracts/runs.js";
import { CHECK_RESULTS, FINDING_KINDS, RECEIPT_KINDS, RUN_PLACES, RUN_ROLES } from "../contracts/runs.js";
import type { TimelineResponse } from "../contracts/timeline.js";
import { pluginRoot, projectIdOf, type RunningServer, startServer } from "./support/server.js";

const run = promisify(execFile);
const harbor = fileURLToPath(new URL("../fixtures/harbor", import.meta.url));
const FILED = "archive/2026-11-18/runs/export-notes";
const FIRST_RECEIPT = "01-write-the-folder-export-w1ex";

/** The archive folders each layout of the plugin gives one shift name, with its numbered repeats, and the date each opens with. */
const LAYOUTS: Readonly<Record<string, string | null>> = {
  "2026-11-18": "2026-11-18",
  "2026-11-18-shift-2": "2026-11-18",
  "export-notes": null,
  "export-notes-shift-2": null,
  "2026-11-28-export-notes": "2026-11-28",
  "2026-11-28-export-notes-shift-2": "2026-11-28",
  "shift-a11ce001e9701101": null,
};
/** A folder that holds only part of a shift's files: the rest was filed elsewhere. */
const PARTIAL = "2026-11-27-export-notes";

const shotOf = (folder: string): string => `<svg xmlns="http://www.w3.org/2000/svg" width="4" height="4"><title>${folder}</title></svg>\n`;

/** Every `archive/<folder>/runs/<name>` on disk that holds a punch list, as the run ids the app gives them. */
const filedOnDisk = async (project: string): Promise<string[]> => {
  const archive = join(project, ".nightshift/archive");
  const ids: string[] = [];
  for (const folder of await readdir(archive, { withFileTypes: true })) {
    if (!folder.isDirectory()) continue;
    const runs = await readdir(join(archive, folder.name, "runs"), { withFileTypes: true }).catch((error: unknown) => {
      if (error instanceof Error && "code" in error && error.code === "ENOENT") return [];
      throw error;
    });
    for (const name of runs) {
      const names = name.isDirectory() ? await readdir(join(archive, folder.name, "runs", name.name)) : [];
      if (names.includes("punch-list.md")) ids.push(`${folder.name}~${name.name}`);
    }
  }
  return ids.sort();
};

describe("records over HTTP", () => {
  let root: string;
  let project: string;
  let projectId: string;
  let app: RunningServer;

  const get = (path: string) => fetch(`${app.url}${path}`, { headers: { [AUTH.headerName]: app.key } });
  const post = (path: string, body: unknown) =>
    fetch(`${app.url}${path}`, { method: "POST", headers: { [AUTH.headerName]: app.key, "content-type": "application/json" }, body: JSON.stringify(body) });
  const runPath = (id: string, rest = "") => `/api/projects/${projectId}/runs/${encodeURIComponent(id)}${rest}`;
  const state = (path: string) => join(project, ".nightshift", path);

  beforeEach(async () => {
    root = await mkdtemp(join(tmpdir(), "nightshift-records-"));
    project = join(root, "harbor");
    await cp(harbor, project, { recursive: true });
    projectId = projectIdOf(project);
    const config = join(root, "config");
    await mkdir(join(config, "nightshift"), { recursive: true });
    await writeFile(join(config, "nightshift", "projects.md"), `${project}\n`);
    app = await startServer({ HOME: root, XDG_CONFIG_HOME: config, NIGHTSHIFT_PLUGIN_ROOT: pluginRoot });
  });

  afterEach(async () => {
    await app.close();
    await rm(root, { recursive: true, force: true });
  });

  /** The same shift filed once in every layout, each copy with a receipt line, a picture and a timeline picture of its own. */
  const fileInEveryLayout = async () => {
    for (const folder of Object.keys(LAYOUTS)) {
      const dir = state(`archive/${folder}/runs/export-notes`);
      if (folder !== "2026-11-18") await cp(state(FILED), dir, { recursive: true });
      const receipt = join(dir, "receipts", `${FIRST_RECEIPT}.md`);
      await writeFile(receipt, `${await readFile(receipt, "utf8")}\n## Evidence\n\nFiled in ${folder}.\n\n![The shot](./${FIRST_RECEIPT}/shot.svg)\n`);
      await mkdir(join(dir, "receipts", FIRST_RECEIPT), { recursive: true });
      await writeFile(join(dir, "receipts", FIRST_RECEIPT, "shot.svg"), shotOf(folder));
      await writeFile(join(dir, "receipts", "timeline.svg"), shotOf(`timeline of ${folder}`));
    }
    await mkdir(state(`archive/${PARTIAL}/runs/export-notes/run/usage`), { recursive: true });
    await cp(state(`${FILED}/run/usage/segments.tsv`), state(`archive/${PARTIAL}/runs/export-notes/run/usage/segments.tsv`));
    await mkdir(state(`archive/${PARTIAL}/runs/export-notes/receipts`), { recursive: true });
    await cp(state(`${FILED}/receipts/README.md`), state(`archive/${PARTIAL}/runs/export-notes/receipts/README.md`));
  };

  it("lists every filed run whatever layout named its archive folder, and opens each one's own records from the list and from a saved link", async () => {
    await fileInEveryLayout();
    const expected = await filedOnDisk(project);
    expect(expected).toEqual(Object.keys(LAYOUTS).map((folder) => `${folder}~export-notes`).sort());

    const list = (await (await get(`/api/projects/${projectId}/runs`)).json()) as RunsResponse;
    const filed = list.runs.filter((entry) => entry.place === RUN_PLACES.filed && entry.role === RUN_ROLES.shift);
    expect(filed.map((entry) => entry.id).sort()).toEqual(expected);
    // Seven runs share one name, and each stays a run of its own; the partial snapshot adds none.
    expect(new Set(filed.map((entry) => entry.id)).size).toBe(7);
    expect(Object.fromEntries(filed.map((entry) => [entry.archive, entry.filedOn]))).toEqual(LAYOUTS);
    expect(list.runs.some((entry) => entry.archive === PARTIAL)).toBe(false);
    expect((await get(runPath(`${PARTIAL}~export-notes`))).status).toBe(404);

    for (const entry of filed) {
      const folder = entry.archive ?? "";
      // Opened from the list, then again as a reload of the saved link would.
      for (const pass of ["list", "reload"]) {
        const opened = await get(runPath(entry.id));
        expect(opened.status, `${entry.id} from the ${pass}`).toBe(200);
        const detail = (await opened.json()) as RunDetail;
        expect(detail.id).toBe(entry.id);
        expect(detail.archive).toBe(folder);
        expect(detail.items.map((item) => item.id)).toEqual(["w1ex", "n2co"]);
        expect(detail.receipts.find((receipt) => receipt.id === FIRST_RECEIPT)?.path).toBe(`.nightshift/archive/${folder}/runs/export-notes/receipts/${FIRST_RECEIPT}.md`);
        expect(detail.evidence.map((file) => file.path)).toContain(`.nightshift/archive/${folder}/runs/export-notes/receipts/${FIRST_RECEIPT}/shot.svg`);
        expect(detail.helpers.map((helper) => helper.id)).toEqual([`${folder}~export-notes-helper-n2co`]);
      }
      const receipt = (await (await get(runPath(entry.id, `/receipts/${FIRST_RECEIPT}`))).json()) as ReceiptDocument;
      expect(receipt.markdown).toContain(`Filed in ${folder}.`);
      expect(receipt.kind).toBe(RECEIPT_KINDS.receipt);
      const shot = await get(runPath(entry.id, `/images/${FIRST_RECEIPT}/shot.svg`));
      expect(await shot.text()).toBe(shotOf(folder));
      expect(await (await get(runPath(entry.id, "/images/timeline.svg"))).text()).toBe(shotOf(`timeline of ${folder}`));
      const timeline = (await (await get(runPath(entry.id, "/timeline"))).json()) as TimelineResponse;
      expect(timeline.runId).toBe(entry.id);
      expect(timeline.events.length).toBeGreaterThan(0);
      // A helper's own page opens from the same folder as its shift.
      expect((await get(runPath(`${folder}~export-notes-helper-n2co`))).status).toBe(200);
      expect(((await (await get(runPath(`${folder}~export-notes-helper-n2co`, "/timeline"))).json()) as TimelineResponse).runId).toBe(entry.id);
    }
  });

  it("keeps a run's morning page and other pages apart from its item receipts, and serves a record as the file it is", async () => {
    const detail = (await (await get(runPath("2026-11-18~export-notes"))).json()) as RunDetail;
    expect(Object.fromEntries(detail.receipts.map((receipt) => [receipt.id, receipt.kind]))).toEqual({
      "01-write-the-folder-export-w1ex": RECEIPT_KINDS.receipt,
      "02-keep-the-column-heading-n2co": RECEIPT_KINDS.receipt,
      "morning-2026-11-18-a11ce001e9701101": RECEIPT_KINDS.morning,
      architecture: RECEIPT_KINDS.page,
      "previous-report": RECEIPT_KINDS.page,
      "shift-map": RECEIPT_KINDS.page,
    });
    const file = await get(`/api/projects/${projectId}/record-files/.nightshift/${FILED}/run/shift-log.md`);
    expect(file.status).toBe(200);
    expect(file.headers.get("content-type")).toBe("text/plain; charset=utf-8");
    expect(file.headers.get("content-security-policy")).toContain("default-src 'none'");
    expect(await file.text()).toBe(await readFile(state(`${FILED}/run/shift-log.md`), "utf8"));
    // A decision gives its path from the records folder; the same file answers.
    expect((await get(`/api/projects/${projectId}/record-files/inbox/decisions/keep-the-column-name-k7qm.md`)).status).toBe(200);
    for (const refused of ["rules.json", ".nightshift/rules.json", "..%2F..%2Fconfig/nightshift/projects.md", `.nightshift/${FILED}/run/usage/segments.tsv`, ".nightshift/runs/tidy-logs/no-such.md"]) {
      expect((await get(`/api/projects/${projectId}/record-files/${refused}`)).status, refused).toBe(404);
    }
  });

  it("reports each gate check from the run's event log with every attempt, and never a check that did not run as passed", async () => {
    const dir = state("runs/tidy-logs");
    const punch = await readFile(join(dir, "punch-list.md"), "utf8");
    await writeFile(join(dir, "punch-list.md"), punch.replace(/## Gates\n[\s\S]*?(?=\n## )/, "## Gates\n\nItem gate: `npm run lint` and `npm test`\n"));
    expect(await readFile(join(dir, "punch-list.md"), "utf8")).toContain("`npm run lint`");
    await mkdir(join(dir, "run/events"), { recursive: true });
    const event = (id: string, at: number, item: string, command: string, exit: number) => JSON.stringify({ id, at, kind: "check", item, reason: "item gate", data: { command, exit } });
    await writeFile(
      join(dir, "run/events/hooks-test.jsonl"),
      [event("e1", 1796150000, "", "npm test", 0), event("e2", 1796150100, "t1dy", "npm test", 1), event("e3", 1796150200, "t1dy", "npm test", 0), event("e4", 1796150300, "t1dy", "npm run lint", 127), "not an event"].join("\n"),
    );
    const detail = (await (await get(runPath("tidy-logs"))).json()) as RunDetail;
    const check = (itemId: string | null, command: string) => detail.checks.find((entry) => entry.itemId === itemId && entry.command === command);
    expect(check(null, "npm test")?.result).toBe(CHECK_RESULTS.passed);
    expect(check("t1dy", "npm test")?.attempts.map((attempt) => [attempt.result, attempt.exit])).toEqual([[CHECK_RESULTS.failed, 1], [CHECK_RESULTS.passed, 0]]);
    expect(check("t1dy", "npm test")?.result).toBe(CHECK_RESULTS.passed);
    expect(check("t1dy", "npm run lint")?.result).toBe(CHECK_RESULTS.unavailable);
    // The second item is still open and nothing ran for it.
    expect(check("r0un", "npm test")).toEqual({ command: "npm test", itemId: "r0un", result: CHECK_RESULTS.pending, attempts: [] });
    expect(detail.checks.filter((entry) => entry.attempts.length === 0).map((entry) => entry.result)).toEqual([CHECK_RESULTS.pending, CHECK_RESULTS.pending]);

    expect(detail.review.findings.filter((finding) => finding.kind === FINDING_KINDS.finished).map((finding) => [finding.itemId, finding.receiptId])).toEqual([["t1dy", "01-drop-empty-log-lines-t1dy"]]);
    expect(detail.review.first).toEqual(["01-drop-empty-log-lines-t1dy"]);
  });

  it("summarises a filed run from its own records only: its carried decision, and the review order its morning page records", async () => {
    const morning = state(`${FILED}/receipts/morning-2026-11-18-a11ce001e9701101.md`);
    await writeFile(morning, `${await readFile(morning, "utf8")}\n## Review first\n\n- [2. Keep the column heading.](./02-keep-the-column-heading-n2co.md) — 1 parked decision\n- [1. Write the folder export.](./01-write-the-folder-export-w1ex.md) — done\n`);
    const filed = (await (await get(runPath("2026-11-18~export-notes"))).json()) as RunDetail;
    expect(filed.review.recordedOrder).toBe(true);
    expect(filed.review.first).toEqual(["02-keep-the-column-heading-n2co", "01-write-the-folder-export-w1ex"]);
    expect(filed.review.findings.filter((finding) => finding.kind === FINDING_KINDS.needsDecision).map((finding) => [finding.decisionId, finding.itemId, finding.receiptId])).toEqual([["k7qm", "n2co", "02-keep-the-column-heading-n2co"]]);
    // The other run of the project names none of it.
    const live = (await (await get(runPath("tidy-logs"))).json()) as RunDetail;
    expect(live.review.findings.some((finding) => finding.kind === FINDING_KINDS.needsDecision)).toBe(false);
    expect(live.review.recordedOrder).toBe(false);
  });

  const UNTAGGED = `# Punch List — Draft\n\n## Gates\n\nItem gate: \`npm test\`\n\n## Items\n\n${Array.from({ length: 26 }, (_, index) => `- [ ] **${String(index + 1)}. Staged item ${String(index + 1)}.**\n  - Verify: it holds`).join("\n\n")}\n`;
  const MIXED = [
    "# Punch List — Mixed",
    "",
    "## Items",
    "",
    "- [x] **Read the list.** <!-- id: aa11 -->",
    "  - Worker: claude model opus",
    "- [ ] **Read the list.**",
    "  - Review: none",
    "- [-] **Name the file.** <!-- id: cc33 -->",
    "- [ ] **Read the list.**",
    "  - Fallback: codex; cursor model grok",
    "",
    "## Notes",
    "",
    "- [ ] not an item",
    "",
  ].join("\n");

  const planOf = async (key: string): Promise<Plan> => ((await (await get(`/api/projects/${projectId}/plans/${key}`)).json()) as { plan: Plan }).plan;
  const shape = (plan: Plan) => plan.items.map((item) => [item.number, item.title, item.state, item.worker, item.review, item.fallback]);

  it("shows a staged draft's items before any has an id, and leaves the file as it was", async () => {
    await writeFile(state("staging/plans/draft.md"), UNTAGGED);
    const draft = await planOf("draft");
    expect(draft.items).toHaveLength(26);
    expect(draft.items.every((item) => item.id === null)).toBe(true);
    expect(draft.items.map((item) => item.number)).toEqual(Array.from({ length: 26 }, (_, index) => index + 1));
    expect(draft.items[25]?.title).toBe("26. Staged item 26.");
    expect(draft.gates).toEqual(["npm test"]);
    expect(draft.path).toBe(".nightshift/staging/plans/draft.md");
    const listed = (await (await get(`/api/projects/${projectId}/plans`)).json()) as { plans: Plan[] };
    expect(listed.plans.find((plan) => plan.key === "draft")?.items).toHaveLength(26);
    expect(await readFile(state("staging/plans/draft.md"), "utf8")).toBe(UNTAGGED);
  });

  it("keeps a mixed draft's order, state and assignments across giving ids and reopening, and writes to an item by its id", async () => {
    await writeFile(state("staging/plans/mixed.md"), MIXED);
    const before = await planOf("mixed");
    expect(before.items.map((item) => item.id)).toEqual(["aa11", null, "cc33", null]);
    expect(shape(before)).toEqual([
      [1, "Read the list.", "ticked", { host: "claude", model: "opus" }, null, []],
      [2, "Read the list.", "open", null, "none", []],
      [3, "Name the file.", "stopped", null, null, []],
      [4, "Read the list.", "open", null, null, [{ host: "codex" }, { host: "cursor", model: "grok" }]],
    ]);
    expect(await readFile(state("staging/plans/mixed.md"), "utf8")).toBe(MIXED);

    const given = await post(`/api/projects/${projectId}/plans/mixed/item-ids`, {});
    expect(given.status).toBe(200);
    const after = ((await given.json()) as { plan: Plan }).plan;
    const ids = after.items.map((item) => item.id ?? "");
    expect([ids[0], ids[2]]).toEqual(["aa11", "cc33"]);
    expect(ids[1]).toMatch(/^[a-z][a-z0-9]{3}$/);
    expect(ids[3]).toMatch(/^[a-z][a-z0-9]{3}$/);
    expect(new Set(ids).size).toBe(4);
    expect(shape(after)).toEqual(shape(before));
    // Only the id marks were added: every other line of the file is as it was.
    const written = await readFile(state("staging/plans/mixed.md"), "utf8");
    expect(written.replaceAll(/ <!-- id: [a-z0-9]+ -->/g, "")).toBe(MIXED.replaceAll(/ <!-- id: [a-z0-9]+ -->/g, ""));
    expect(written).toContain("- [ ] not an item\n");

    // Reopened, and given ids a second time: nothing moves.
    expect((await planOf("mixed")).items.map((item) => item.id)).toEqual(ids);
    await post(`/api/projects/${projectId}/plans/mixed/item-ids`, {});
    expect(await readFile(state("staging/plans/mixed.md"), "utf8")).toBe(written);

    // The last of three items with one title is changed by its own id; the other two keep theirs.
    const assigned = await post(`/api/projects/${projectId}/plans/mixed/items/${ids[3] ?? ""}/assignment`, { worker: { host: "cursor" } });
    expect(assigned.status).toBe(200);
    const saved = await planOf("mixed");
    expect(saved.items.map((item) => item.worker)).toEqual([{ host: "claude", model: "opus" }, null, null, { host: "cursor" }]);
    expect(saved.items.map((item) => item.id)).toEqual(ids);
    expect((await post(`/api/projects/${projectId}/plans/no-such-plan/item-ids`, {})).status).toBe(404);
  });

  it("hands the branch and the member settings Start was given to ns start-run, which records them for the run", async () => {
    const started = await post(`/api/projects/${projectId}/runs`, { plan: "label-the-folders", host: "claude", branch: "shift/label-the-folders", settings: "mina" });
    // The fixture names no work target, so the preflight that follows may refuse the worker; the run's choices are on record either way.
    expect([200, 409]).toContain(started.status);
    const firstLine = async (file: string) => (await readFile(state(`runs/label-the-folders/run/${file}`), "utf8")).split("\n")[0];
    expect(await firstLine("branch")).toBe("shift/label-the-folders");
    expect(await firstLine("member-settings")).toBe("mina");
    // A branch name the request cannot carry starts nothing.
    const refused = await post(`/api/projects/${projectId}/runs`, { plan: "retry-a-failed-export", host: "claude", branch: "no..such" });
    expect(refused.status).toBe(400);
    expect((await readdir(state("runs"))).sort()).toEqual(["label-the-folders", "tidy-logs"]);
  }, 90_000);

  it("offers Start the checkout's branch, its other branches, the member settings and the coordinator default", async () => {
    const git = (...args: string[]) => run("git", args, { cwd: project });
    await git("init", "-q", "-b", "main");
    await git("config", "user.email", "dev@example.com");
    await git("config", "user.name", "tester");
    await git("commit", "-q", "--allow-empty", "-m", "start");
    await git("branch", "shift/retry-the-export");
    await git("checkout", "-q", "-b", "shift/2026-12-06-a-local-ui");
    const options = (await (await get(`/api/projects/${projectId}/start-options`)).json()) as StartOptions;
    expect(options.branch).toBe("shift/2026-12-06-a-local-ui");
    expect(options.branches).toEqual(["main", "shift/2026-12-06-a-local-ui", "shift/retry-the-export"]);
    expect(options.settings).toEqual(["jules", "mina"]);
    expect(options.coordinator).toEqual({ host: expect.any(String) as string, model: expect.any(String) as string, effort: expect.any(String) as string });
  });
});
