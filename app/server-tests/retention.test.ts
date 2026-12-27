import { execFile } from "node:child_process";
import { cp, mkdir, readFile, realpath, rm, stat, writeFile } from "node:fs/promises";
import { join, normalize } from "node:path";
import { fileURLToPath } from "node:url";
import { promisify } from "node:util";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { AUTH, ERROR_CODES } from "../contracts/api.js";
import type { RetentionApplied, RetentionExported, RetentionPreview, RetentionRestored } from "../contracts/health.js";
import { HEALTH_PATHS } from "../contracts/health.js";
import { coreBinary, nsChildEnv, personEnv, pluginRoot, projectIdOf, registerProjects, removeFolder, startServer, temporaryFolder, type RunningServer } from "./support/server.js";
import { readList, writeList } from "./support/lists.js";

const run = promisify(execFile);
const harbor = fileURLToPath(new URL("../fixtures/harbor", import.meta.url));
const DONE = "# Punch List — old\n\n## Items\n\n- [x] **1. Done.** <!-- id: ol11 -->\n";

describe("history retention from the app", () => {
  let root: string;
  let project: string;
  let app: RunningServer;
  const state = (rel: string) => join(project, ".nightshift", rel);
  const path = (template: string) => template.replace(":projectId", projectIdOf(project));
  const exists = (file: string) => stat(file).then(() => true, () => false);
  const send = async (template: string, body?: unknown): Promise<{ status: number; body: unknown }> => {
    const answer = await fetch(`${app.url}${path(template)}`, {
      method: body === undefined ? "GET" : "POST",
      headers: { [AUTH.headerName]: app.key, "content-type": "application/json" },
      ...(body === undefined ? {} : { body: JSON.stringify(body) }),
    });
    return { status: answer.status, body: await answer.json() };
  };

  const read = async <T,>(template: string, body?: unknown): Promise<T> => (await send(template, body)).body as T;

  beforeEach(async () => {
    root = await realpath(await temporaryFolder("nightshift-retention-"));
    project = join(root, "harbor");
    await cp(harbor, project, { recursive: true });
    // A shift filed long ago, beside the fixture's recent one, and a year's retention.
    await mkdir(state("archive/2024-01-01/receipts"), { recursive: true });
    await writeList(state("archive/2024-01-01"), DONE);
    await writeFile(state("archive/2024-01-01/receipts/01-done-ol11.md"), "# 1. Done\n");
    const rules = JSON.parse(await readFile(state("rules.json"), "utf8")) as Record<string, unknown>;
    rules.retention = { runtimeLogDays: 0, archiveDays: 365 };
    await writeFile(state("rules.json"), `${JSON.stringify(rules, null, 2)}\n`);
    const config = await registerProjects(root, [project]);
    app = await startServer({ HOME: root, XDG_CONFIG_HOME: config, NIGHTSHIFT_PLUGIN_ROOT: pluginRoot });
  });

  afterEach(async () => {
    await app.close();
    await removeFolder(root);
  });

  it("previews what the command line previews, and refuses to remove while a run is armed", async () => {
    const answered = await send(HEALTH_PATHS.retention);
    expect(answered.status, app.log()).toBe(200);
    const preview = { body: answered.body as RetentionPreview };
    expect(preview.body.candidates.map((c) => [normalize(c.path), c.category, c.rule])).toEqual([[state("archive/2024-01-01"), "filedShifts", "archiveDays=365"]]);
    expect(preview.body.armed).toBe("tidy-logs");
    expect(preview.body.storage.map((s) => s.category)).toEqual(["filedShifts", "runtimeLogs", "evidence", "receipts", "historyDetail"]);
    const cli = await run(coreBinary(), ["retain-history", "--project", project, "--json"], { env: personEnv({ ...nsChildEnv(), HOME: root, NIGHTSHIFT_PLUGIN_ROOT: pluginRoot }) });
    expect(JSON.parse(cli.stdout)).toEqual(preview.body);

    const refused = await send(HEALTH_PATHS.retention, { approved: preview.body.candidates });
    expect(refused.status).toBe(409);
    expect(refused.body).toMatchObject({ error: ERROR_CODES.nsRefused, words: { key: "historyArmedShift", values: { shift: "tidy-logs" } } });
    expect(await exists(state("archive/2024-01-01"))).toBe(true);
    expect((await send(HEALTH_PATHS.retention, { approved: [] })).status).toBe(400);
  });

  it("exports, removes only the approved candidate that is unchanged, and restores it", async () => {
    await rm(state("shifts/tidy-logs/runtime/.shift-armed"));
    const preview = await read<RetentionPreview>(HEALTH_PATHS.retention);
    const candidate = preview.candidates[0];
    if (candidate === undefined) throw new Error(`no candidate: ${JSON.stringify(preview)}`);
    expect(candidate.exported).toBe(false);

    // Nothing says where a folder without its top is, so none is made for it.
    expect((await send(HEALTH_PATHS.retentionExport, { dir: "exports" })).status).toBe(409);
    expect(await exists(join(project, "exports"))).toBe(false);
    const sent = await send(HEALTH_PATHS.retentionExport, { dir: "~/exports" });
    expect(sent.status, app.log()).toBe(200);
    const exported = { body: sent.body as RetentionExported };
    expect(exported.body).toMatchObject({ verified: true, files: 3, items: [candidate.path] });
    expect(await exists(exported.body.archive)).toBe(true);
    const again = (await read<RetentionPreview>(HEALTH_PATHS.retention)).candidates[0];
    expect(again).toMatchObject({ exported: true, exportedTo: exported.body.archive });

    // A stale approval is skipped with its reason; the current one removes it.
    const stale = await read<RetentionApplied>(HEALTH_PATHS.retention, { approved: [{ path: candidate.path, fingerprint: "0000000000000000" }] });
    expect(stale.removed).toEqual([]);
    expect(stale.skipped[0]?.reason).toContain("changed since the preview");
    const done = await send(HEALTH_PATHS.retention, { approved: [candidate] });
    expect(done.status, app.log()).toBe(200);
    const applied = { body: done.body as RetentionApplied };
    expect(applied.body.removed).toEqual([{ path: candidate.path, bytes: candidate.bytes, missing: false }]);
    expect(await exists(state("archive/2024-01-01"))).toBe(false);
    expect(await readFile(state("archive/retention-log.md"), "utf8")).toContain(`exported to ${exported.body.archive}`);

    const back = await send(HEALTH_PATHS.retentionRestore, { archive: exported.body.archive });
    expect(back.status, app.log()).toBe(200);
    const restored = { body: back.body as RetentionRestored };
    expect(restored.body).toMatchObject({ verified: true, files: 3 });
    expect(await readList(state("archive/2024-01-01"))).toBe(DONE);
    // A path that is no export is named, with what to give instead.
    const missing = join(root, "nothing.tar.gz");
    const wrong = await send(HEALTH_PATHS.retentionRestore, { archive: missing });
    expect(wrong.status).toBe(409);
    expect(wrong.body).toMatchObject({ error: ERROR_CODES.nsRefused, words: { key: "restoreNotAFile", values: { archive: missing } } });
  });
});
