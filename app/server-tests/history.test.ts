import { cp, mkdir, readFile, rename, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { API_PATHS, ERROR_CODES } from "../contracts/api.js";
import type { ProjectHistory, UsageOverview } from "../contracts/history.js";
import { SHIFT_PATHS, type ShiftsResponse } from "../contracts/shifts.js";
import { call, projectIdOf, removeFolder, startServer, temporaryFolder, type RunningServer } from "./support/server.js";
import { writeList } from "./support/lists.js";

const harbor = fileURLToPath(new URL("../fixtures/harbor", import.meta.url));

describe("history and usage over HTTP", () => {
  let root: string;
  let project: string;
  let app: RunningServer;

  beforeEach(async () => {
    root = await temporaryFolder("nightshift-history-");
    project = join(root, "harbor");
    await cp(harbor, project, { recursive: true });
    await mkdir(join(root, "config", "nightshift"), { recursive: true });
    await writeFile(join(root, "config", "nightshift", "projects.md"), `${project}\n`);
    app = await startServer({ HOME: root, XDG_CONFIG_HOME: join(root, "config") });
  });

  afterEach(async () => {
    await app.close();
    await removeFolder(root);
  });

  it("reads the filed shifts, the condensed subjects and every shift's sessions", async () => {
    const history = (await (await call(app, API_PATHS.projectHistory.replace(":projectId", projectIdOf(project)))).json()) as ProjectHistory;
    expect(history.entries.map((entry) => [entry.folder, entry.title, entry.version, entry.outcome, entry.records])).toEqual([
      // The folder has another name now; the shift's own identity still leads to its records.
      ["2026-11-18", "Export notes to a folder", "0.53.0", "2/2 ticked", "export-notes~export-notes"],
    ]);
    expect(history.subjects.map((subject) => subject.name)).toEqual(["export-notes"]);
    expect(history.condensed).toContain("export-notes");
    expect(history.usage.total).toMatchObject({ workingSeconds: 8100, pausedSeconds: 1200, input: 2300, output: 900 });
    expect(history.usage.total.pauses).toEqual([{ reason: "usage limit", seconds: 1200 }]);
    // What its agents spent is the shift's, and each shift stands once.
    expect(history.usage.byShift.map((run) => [run.shift, run.id, run.title, run.filed, run.teammate])).toEqual([
      ["export-notes", "export-notes~export-notes", "Export notes to a folder", true, "mina"],
      ["tidy-logs", "tidy-logs", "Tidy the logs", false, "jules"],
    ]);
  });

  it("counts a person who works on two computers once", async () => {
    const started = (computer: string, shift: string) => `# Record — ${shift}\n\n- started · mina · 2026-11-20 09:00 (UTC+04:00) · revision 6f5e4d3c2b1a · computer ${computer} · shift ${shift}\n`;
    await writeFile(join(project, ".nightshift", "archive", "export-notes", "plan-record.md"), started("laptop", "export-notes"));
    await writeFile(join(project, ".nightshift", "shifts", "tidy-logs", "plan-record.md"), started("desk", "tidy-logs"));
    const { usage } = (await (await call(app, API_PATHS.projectHistory.replace(":projectId", projectIdOf(project)))).json()) as ProjectHistory;
    expect(usage.teammates).toEqual(["mina"]);
    expect(usage.byTeammate.map((each) => each.teammate)).toEqual(["mina"]);
    expect(usage.byShift.map((run) => run.teammate)).toEqual(["mina", "mina"]);
  });

  it("shows the shifts a project files in a folder of its own choice, and opens one", async () => {
    const state = join(project, ".nightshift");
    const at = (path: string) => path.replace(":projectId", projectIdOf(project));
    const filed = async () => ((await (await call(app, at(SHIFT_PATHS.shifts))).json()) as ShiftsResponse).shifts.filter((shift) => shift.archive !== null).map((shift) => shift.id);
    const before = await filed();
    expect(before).toContain("export-notes~export-notes");
    const settings = join(state, "rules.json");
    const rules = JSON.parse(await readFile(settings, "utf8")) as Record<string, unknown>;
    await mkdir(join(state, "history"));
    await rename(join(state, "archive"), join(state, "history", "filed"));
    await writeFile(settings, JSON.stringify({ ...rules, archive: { root: "history/filed" } }));
    expect(await filed()).toEqual(before);
    expect((await call(app, `${at(SHIFT_PATHS.shifts)}/export-notes~export-notes`)).status).toBe(200);
    const history = (await (await call(app, at(API_PATHS.projectHistory))).json()) as ProjectHistory;
    expect(history.entries.map((entry) => entry.title)).toEqual(["Export notes to a folder"]);
  });

  it("keeps apart the shifts that share a day's folder, also once one of them lost its records", async () => {
    const archive = join(project, ".nightshift", "archive");
    const second = join(archive, "2026-08-01", "runs", "second");
    await mkdir(second, { recursive: true });
    await writeList(second, "# Punch List — Second of the day\n\n## Items\n\n- [x] **1. Wire it.** <!-- id: w1re -->\n");
    await writeFile(join(second, ".shift-id"), "cc22\n");
    const entry = (title: string, id: string | null) => `\n## 2026-08-01 — ${title}\n\nOutcome: 1/1 ticked\n${id === null ? "" : `Host: claude · shift ${id}\n`}`;
    const read = async () => ((await (await call(app, API_PATHS.projectHistory.replace(":projectId", projectIdOf(project)))).json()) as ProjectHistory).entries.map(({ title, records }) => [title, records]);
    await writeFile(join(archive, "history-index.md"), `# History\n${entry("First of the day", "cc11")}${entry("Second of the day", "cc22")}`);
    expect(await read()).toEqual([["First of the day", null], ["Second of the day", "2026-08-01~second"]]);
    // Entries that name no identity still share the records out, one shift to each.
    await writeFile(join(archive, "history-index.md"), `# History\n${entry("First of the day", null)}${entry("Second", null)}`);
    expect(await read()).toEqual([["First of the day", null], ["Second", "2026-08-01~second"]]);
  });

  it("narrows usage to a model but keeps every model to choose from, and refuses a backwards period", async () => {
    const haiku = (await (await call(app, `${API_PATHS.usage}?model=claude-haiku`)).json()) as UsageOverview;
    expect(haiku.total.workingSeconds).toBe(1800);
    expect(haiku.byModel.map((model) => model.model)).toEqual(["claude-haiku"]);
    expect(haiku.models).toEqual(["claude-haiku", "claude-sonnet", "composer-2.5"]);
    const backwards = await call(app, `${API_PATHS.usage}?from=5&to=4`);
    expect(backwards.status).toBe(400);
    expect(((await backwards.json()) as { error: string }).error).toBe(ERROR_CODES.invalidRequest);
    expect((await call(app, API_PATHS.projectHistory.replace(":projectId", "nope"))).status).toBe(404);
  });
});
