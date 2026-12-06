import { mkdir, mkdtemp, rm, symlink, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { afterEach, describe, expect, it } from "vitest";
import type { PauseTotal, RunUsage, UsageOverview, UsageTotals } from "../../contracts/history.js";
import { PROJECT_STATES } from "../../contracts/projects.js";
import { HistoryService } from "../application/history/history-service.js";
import { projectIdOf } from "../domain/project.js";
import { historyRecords } from "./history-records.js";

const silent = { info: () => undefined, warn: () => undefined, error: () => undefined };
const roots: string[] = [];

const project = async (): Promise<string> => {
  const root = await mkdtemp(join(tmpdir(), "history-records-"));
  roots.push(root);
  return root;
};

afterEach(async () => {
  await Promise.all(roots.splice(0).map((root) => rm(root, { recursive: true, force: true })));
});

const session = (input: number): string => `shift 1 2 10 ${String(input)} 1 ticked host=claude/claude-haiku run=demo`;

describe("history record files", () => {
  it("uses the ledger when the run has one, and skips a linked receipt", async () => {
    const root = await project();
    const run = join(root, ".nightshift", "runs", "demo");
    await mkdir(join(run, "receipts"), { recursive: true });
    await mkdir(join(run, "run", "item-sessions"), { recursive: true });
    await writeFile(join(run, "receipts", "01-real.md"), `<!-- session-data\n${session(1)}\n-->\n`);
    await writeFile(join(run, "run", "item-sessions", "01-real.md.tsv"), `${session(5)}\n`);
    await writeFile(join(run, "receipts", "02-outside.md"), `<!-- session-data\n${session(999)}\n-->\n`);
    await symlink(join(run, "receipts", "02-outside.md"), join(run, "receipts", "03-linked.md"));
    await writeFile(join(run, "run", "member-settings"), "mina\n");

    const records = await historyRecords(silent).read(root);
    const demo = records.runs.find((item) => item.name === "demo");
    expect(demo?.member).toBe("mina");
    expect(demo?.filed).toBe(false);
    expect(demo?.lines).toEqual([session(5), session(999)]);
  });

  it("does not read a receipt once an empty ledger is there", async () => {
    const root = await project();
    const run = join(root, ".nightshift", "runs", "demo");
    await mkdir(join(run, "receipts"), { recursive: true });
    await mkdir(join(run, "run", "item-sessions"), { recursive: true });
    await writeFile(join(run, "receipts", "01-real.md"), `<!-- session-data\n${session(7)}\n-->\n`);
    await writeFile(join(run, "run", "item-sessions", "01-real.md.tsv"), "");
    const records = await historyRecords(silent).read(root);
    expect(records.runs[0]?.lines).toEqual([]);
  });

  it("reads an older index name and ignores a linked one", async () => {
    const root = await project();
    const archive = join(root, ".nightshift", "archive");
    await mkdir(archive, { recursive: true });
    await writeFile(join(archive, "secret.md"), "## secret — Do not read (0.1.0)\n");
    await symlink(join(archive, "secret.md"), join(archive, "history-index.md"));
    await writeFile(join(archive, "index.md"), "# Archived shifts\n\n## 2026-01-01 — Old shift (0.1.0)\nusage: none\n");
    const withOlder = await historyRecords(silent).read(root);
    expect(withOlder.indexText).toContain("Old shift");
    expect(withOlder.indexText).not.toContain("Do not read");

    await writeFile(join(archive, "index.md"), "# Notes\n\nNot an index.\n");
    const ignored = await historyRecords(silent).read(root);
    expect(ignored.indexText).toBeNull();
  });

  it("does not follow a linked run folder", async () => {
    const root = await project();
    const real = join(root, "outside");
    await mkdir(join(real, "receipts"), { recursive: true });
    await writeFile(join(real, "receipts", "01-real.md"), `<!-- session-data\n${session(40)}\n-->\n`);
    await mkdir(join(root, ".nightshift", "runs"), { recursive: true });
    await symlink(real, join(root, ".nightshift", "runs", "linked"));
    const records = await historyRecords(silent).read(root);
    expect(records.runs).toEqual([]);
  });
});

const harborPath = fileURLToPath(new URL("../../fixtures/harbor", import.meta.url));
const keelPath = fileURLToPath(new URL("../../fixtures/keel", import.meta.url));
const harborId = projectIdOf(harborPath);
const keelId = projectIdOf(keelPath);
const limit: readonly PauseTotal[] = [{ reason: "usage limit", seconds: 1200 }];

/** Figures worked out by hand from the five session lines in the fixture projects. */
const measured = (
  workingSeconds: number,
  pausedSeconds: number,
  input: number,
  output: number,
  cacheWrite: number,
  cacheRead: number,
  reasoning: number,
  pauses: readonly PauseTotal[] = [],
): UsageTotals => ({ workingSeconds, pausedSeconds, pauses, input, cacheWrite, cacheRead, output, reasoning });

const fixtureService = new HistoryService(
  {
    list: () => ({
      listPath: "/tmp/projects.md",
      projects: [
        { id: harborId, name: "harbor", path: harborPath, state: PROJECT_STATES.ready },
        { id: keelId, name: "keel", path: keelPath, state: PROJECT_STATES.ready },
      ],
    }),
  },
  historyRecords(silent),
);

const run = (overview: UsageOverview, name: string): RunUsage => {
  const found = overview.byRun.find((item) => item.run === name);
  if (found === undefined) throw new Error(`missing run ${name}`);
  return found;
};

describe("fixture history and usage", () => {
  it("adds every session up by run, model, project and teammate", async () => {
    const overview = await fixtureService.overview();

    // export-notes 3600+2700, tidy-logs 1800, count-lines 900, sort-index 900.
    expect(overview.total).toEqual(measured(9900, 1200, 2520, 1000, 370, 6440, 123, limit));
    expect(overview.byRun).toHaveLength(5);

    expect(run(overview, "export-notes")).toMatchObject({
      projectId: harborId,
      filed: true,
      teammate: "mina",
      totals: measured(3600, 0, 1000, 400, 200, 3000, 50),
    });
    expect(run(overview, "export-notes-helper-n2co")).toMatchObject({
      projectId: harborId,
      filed: true,
      teammate: "mina",
      totals: measured(2700, 1200, 800, 300, 100, 2000, 40, limit),
    });
    expect(run(overview, "tidy-logs")).toMatchObject({
      projectId: harborId,
      filed: false,
      teammate: "jules",
      totals: measured(1800, 0, 500, 200, 50, 1000, 20),
    });
    expect(run(overview, "count-lines")).toMatchObject({
      projectId: keelId,
      filed: true,
      teammate: "jules",
      totals: measured(900, 0, 100, 40, 10, 200, 5),
    });
    expect(run(overview, "sort-index")).toMatchObject({
      projectId: keelId,
      filed: false,
      teammate: "jules",
      totals: measured(900, 0, 120, 60, 10, 240, 8),
    });

    // harbor 3600+2700+1800; keel 900+900.
    expect(overview.byProject).toEqual([
      { projectId: harborId, name: "harbor", totals: measured(8100, 1200, 2300, 900, 350, 6000, 110, limit) },
      { projectId: keelId, name: "keel", totals: measured(1800, 0, 220, 100, 20, 440, 13) },
    ]);

    // claude-sonnet is export-notes plus count-lines; claude-haiku is tidy-logs plus sort-index.
    expect(overview.byModel).toEqual([
      { model: "claude-haiku", host: "claude", totals: measured(2700, 0, 620, 260, 60, 1240, 28) },
      { model: "claude-sonnet", host: "claude", totals: measured(4500, 0, 1100, 440, 210, 3200, 55) },
      { model: "composer-2.5", host: "cursor", totals: measured(2700, 1200, 800, 300, 100, 2000, 40, limit) },
    ]);

    // mina is the export-notes shift, helper included. jules is the other three runs.
    expect(overview.byTeammate).toEqual([
      { teammate: "jules", totals: measured(3600, 0, 720, 300, 70, 1440, 33) },
      { teammate: "mina", totals: measured(6300, 1200, 1800, 700, 300, 5000, 90, limit) },
    ]);
  });

  it("returns the filed history as the index records it", async () => {
    const harbor = await fixtureService.project(harborId);
    const keel = await fixtureService.project(keelId);
    expect(harbor?.entries).toEqual([
      {
        folder: "2026-11-18",
        title: "Export notes to a folder",
        version: "0.53.0",
        objective: "Export notes to a folder",
        contracts: "w1ex n2co",
        verification: "fast",
        sources: "the notes folder in this project",
        limits: "4h, no elevation",
        hostLine:
          "claude · shift a11ce001e9701101 · work target: harbor, repository · branch shift/export-notes from 1111111111111111111111111111111111111111",
        host: "claude",
        shiftId: "a11ce001e9701101",
        workTarget: "harbor, repository",
        branch: "shift/export-notes",
        base: "1111111111111111111111111111111111111111",
        outcome: "2/2 ticked",
        evidence: "2026-11-18/runs/export-notes/receipts/morning-2026-11-18-a11ce001e9701101.md",
        commits: "2, tip 2222222222222222222222222222222222222222",
        duration: "2026-11-18T02:00:00Z → 2026-11-18T04:20:00Z",
        usage: "1h 45m working, 20m paused for a usage limit, input 1800, output 700",
        ending: "done",
        openItems: "none",
        earlier: "none",
        recordGaps: "none",
      },
    ]);
    expect(harbor?.condensed).toBe("The export-notes shift is the only filed shift. Its open decision was carried forward.");
    expect(harbor?.subjects.map((subject) => subject.name)).toEqual(["export-notes"]);
    expect(harbor?.subjects[0]?.text).toContain("Covers: 2026-11-18");
    // The index states input 1800 for the filed shift. Live tidy-logs adds its own 500, and the index line is not added again.
    expect(harbor?.usage.total.input).toBe(2300);
    expect(harbor?.usage.total.output).toBe(900);

    expect(keel?.entries[0]).toMatchObject({
      folder: "2026-10-02",
      title: "Count the lines",
      version: "0.53.0",
      shiftId: "c33df003e9703303",
      host: "claude",
      usage: "15m working, input 100, output 40",
      ending: "done",
      openItems: "none",
    });
    expect(keel?.condensed).toBeNull();
    expect(keel?.subjects).toEqual([]);
    expect(keel?.usage.total).toEqual(measured(1800, 0, 220, 100, 20, 440, 13));
  });
});
