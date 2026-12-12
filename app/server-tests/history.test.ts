import { cp, mkdir, mkdtemp, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { API_PATHS, ERROR_CODES } from "../contracts/api.js";
import type { ProjectHistory, UsageOverview } from "../contracts/history.js";
import { call, projectIdOf, type RunningServer, startServer } from "./support/server.js";

const harbor = fileURLToPath(new URL("../fixtures/harbor", import.meta.url));

describe("history and usage over HTTP", () => {
  let root: string;
  let project: string;
  let app: RunningServer;

  beforeEach(async () => {
    root = await mkdtemp(join(tmpdir(), "nightshift-history-"));
    project = join(root, "harbor");
    await cp(harbor, project, { recursive: true });
    await mkdir(join(root, "config", "nightshift"), { recursive: true });
    await writeFile(join(root, "config", "nightshift", "projects.md"), `${project}\n`);
    app = await startServer({ HOME: root, XDG_CONFIG_HOME: join(root, "config") });
  });

  afterEach(async () => {
    await app.close();
    await rm(root, { recursive: true, force: true });
  });

  it("reads the filed shifts, the condensed subjects and every run's sessions", async () => {
    const history = (await (await call(app, API_PATHS.projectHistory.replace(":projectId", projectIdOf(project)))).json()) as ProjectHistory;
    expect(history.entries.map((entry) => [entry.folder, entry.title, entry.version, entry.outcome])).toEqual([
      ["2026-11-18", "Export notes to a folder", "0.53.0", "2/2 ticked"],
    ]);
    expect(history.subjects.map((subject) => subject.name)).toEqual(["export-notes"]);
    expect(history.condensed).toContain("export-notes");
    expect(history.usage.total).toMatchObject({ workingSeconds: 8100, pausedSeconds: 1200, input: 2300, output: 900 });
    expect(history.usage.total.pauses).toEqual([{ reason: "usage limit", seconds: 1200 }]);
    expect(history.usage.byRun.map((run) => [run.run, run.filed, run.teammate])).toEqual([
      ["export-notes", true, "mina"],
      ["export-notes-helper-n2co", true, "mina"],
      ["tidy-logs", false, "jules"],
    ]);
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
