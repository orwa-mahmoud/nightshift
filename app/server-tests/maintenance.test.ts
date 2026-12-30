import { cp, mkdir, readFile, stat, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { AUTH } from "../contracts/api.js";
import type { CleanHistoryEntry, CleanPass } from "../contracts/health.js";
import { CLEAN_WHYS, HEALTH_PATHS } from "../contracts/health.js";
import { pluginRoot, projectIdOf, registerProjects, removeFolder, startServer, temporaryFolder, type RunningServer } from "./support/server.js";
import { writeList } from "./support/lists.js";

const harbor = fileURLToPath(new URL("../fixtures/harbor", import.meta.url));

describe("Cleaner from the app", () => {
  let root: string;
  let project: string;
  let app: RunningServer;
  const headers = () => ({ [AUTH.headerName]: app.key, "content-type": "application/json" });
  const path = (template: string) => template.replace(":projectId", projectIdOf(project));
  const exists = (file: string) => stat(file).then(() => true, () => false);

  beforeEach(async () => {
    root = await temporaryFolder("nightshift-maintenance-");
    project = join(root, "harbor");
    await cp(harbor, project, { recursive: true });
    // A finished run that left its pulse and list marker behind.
    const run = join(project, ".nightshift", "shifts", "swept");
    await mkdir(join(run, "runtime"), { recursive: true });
    await writeList(run, "# Punch List — swept\n\n## Items\n\n- [x] **1. Done.** <!-- id: sw11 -->\n");
    await writeFile(join(run, "runtime", ".shift-pulse"), "pulse\n");
    await writeFile(join(run, "runtime", "shift-log.md"), "# Shift log\n");
    const config = await registerProjects(root, [project]);
    app = await startServer({ HOME: root, XDG_CONFIG_HOME: config, NIGHTSHIFT_PLUGIN_ROOT: pluginRoot });
  });

  afterEach(async () => {
    await app.close();
    await removeFolder(root);
  });

  it("previews without changing anything, applies to the run named, and lists the pass in the history", async () => {
    const pulse = join(project, ".nightshift", "shifts", "swept", "runtime", ".shift-pulse");
    const preview = await fetch(`${app.url}${path(HEALTH_PATHS.clean)}?shift=swept`, { headers: headers() });
    expect(preview.status, app.log()).toBe(200);
    const found = (await preview.json()) as CleanPass;
    expect(found.candidates.map((c) => [c.key, c.reason, c.why])).toEqual([["pulse", "its shift finished", "shiftFinished"]]);
    expect([...found.candidates, ...found.skipped].filter(({ why }) => why === undefined || !CLEAN_WHYS.includes(why))).toEqual([]);
    expect(found.protected.files).toBeGreaterThan(0);
    expect(await exists(pulse)).toBe(true);

    const applied = await fetch(`${app.url}${path(HEALTH_PATHS.clean)}`, { method: "POST", headers: headers(), body: JSON.stringify({ shift: "swept" }) });
    expect(applied.status, app.log()).toBe(200);
    const done = (await applied.json()) as CleanPass;
    expect(done.removed?.map((r) => r.freed.most)).toEqual([done.candidates[0]?.freed.most]);
    expect(done.failed).toEqual([]);
    expect(await exists(pulse)).toBe(false);
    expect(await readFile(join(project, ".nightshift", "shifts", "swept", "runtime", "shift-log.md"), "utf8")).toContain("cleaner: removed 1 leftover(s)");

    const history = (await (await fetch(`${app.url}${path(HEALTH_PATHS.cleanHistory)}`, { headers: headers() })).json()) as { entries: CleanHistoryEntry[] };
    expect(history.entries[0]).toMatchObject({ shift: "swept" });
    expect(history.entries[0]?.did).toEqual({ removed: true, files: 1, freed: done.removed?.[0]?.freed, changed: 0, failed: 0 });
  });
});
