import { cp, mkdir, mkdtemp, readFile, rm, stat, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { AUTH } from "../contracts/api.js";
import type { CleanHistoryEntry, CleanPass } from "../contracts/health.js";
import { HEALTH_PATHS } from "../contracts/health.js";
import { pluginRoot, projectIdOf, type RunningServer, startServer } from "./support/server.js";

const harbor = fileURLToPath(new URL("../fixtures/harbor", import.meta.url));

describe("Cleaner from the app", () => {
  let root: string;
  let project: string;
  let app: RunningServer;
  const headers = () => ({ [AUTH.headerName]: app.key, "content-type": "application/json" });
  const path = (template: string) => template.replace(":projectId", projectIdOf(project));
  const exists = (file: string) => stat(file).then(() => true, () => false);

  beforeEach(async () => {
    root = await mkdtemp(join(tmpdir(), "nightshift-maintenance-"));
    project = join(root, "harbor");
    await cp(harbor, project, { recursive: true });
    // A finished run that left its pulse and list marker behind.
    const run = join(project, ".nightshift", "runs", "swept");
    await mkdir(join(run, "run"), { recursive: true });
    await writeFile(join(run, "punch-list.md"), "# Punch List — swept\n\n## Items\n\n- [x] **1. Done.** <!-- id: sw11 -->\n");
    await writeFile(join(run, "run", ".shift-pulse"), "pulse\n");
    await writeFile(join(run, "run", "shift-log.md"), "# Shift log\n");
    const config = join(root, "config");
    await mkdir(join(config, "nightshift"), { recursive: true });
    await writeFile(join(config, "nightshift", "projects.md"), `${project}\n`);
    app = await startServer({ HOME: root, XDG_CONFIG_HOME: config, NIGHTSHIFT_PLUGIN_ROOT: pluginRoot });
  });

  afterEach(async () => {
    await app.close();
    await rm(root, { recursive: true, force: true });
  });

  it("previews without changing anything, applies to the run named, and lists the pass in the history", async () => {
    const pulse = join(project, ".nightshift", "runs", "swept", "run", ".shift-pulse");
    const preview = await fetch(`${app.url}${path(HEALTH_PATHS.clean)}?run=swept`, { headers: headers() });
    expect(preview.status, app.log()).toBe(200);
    const found = (await preview.json()) as CleanPass;
    expect(found.candidates.map((c) => [c.key, c.reason])).toEqual([["pulse", "its run finished"]]);
    expect(found.protected.files).toBeGreaterThan(0);
    expect(await exists(pulse)).toBe(true);

    const applied = await fetch(`${app.url}${path(HEALTH_PATHS.clean)}`, { method: "POST", headers: headers(), body: JSON.stringify({ run: "swept" }) });
    expect(applied.status, app.log()).toBe(200);
    const done = (await applied.json()) as CleanPass;
    expect(done.removed?.map((r) => r.bytes)).toEqual([6]);
    expect(done.failed).toEqual([]);
    expect(await exists(pulse)).toBe(false);
    expect(await readFile(join(project, ".nightshift", "runs", "swept", "run", "shift-log.md"), "utf8")).toContain("cleaner: removed 1 leftover(s)");

    const history = (await (await fetch(`${app.url}${path(HEALTH_PATHS.cleanHistory)}`, { headers: headers() })).json()) as { entries: CleanHistoryEntry[] };
    expect(history.entries[0]).toMatchObject({ run: "swept" });
    expect(history.entries[0]?.text).toContain("reclaimed 6 bytes");
  });
});
