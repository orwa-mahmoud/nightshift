import { mkdir, mkdtemp, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { RECORD_FOLDERS } from "./config.js";
import { expandRecordFolders, recordWatcher } from "./record-watcher.js";

const silent = { info: () => undefined, warn: () => undefined, error: () => undefined };
const settle = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

describe("the record watcher", () => {
  let project: string;
  let root: string;

  beforeEach(async () => {
    project = await mkdtemp(join(tmpdir(), "nightshift-watch-"));
    root = join(project, ".nightshift");
    await mkdir(join(root, "runs", "first", "run", "evidence", "copy", "node_modules", "pkg"), { recursive: true });
    await mkdir(join(root, "worktrees", "abc", "src"), { recursive: true });
    await mkdir(join(root, "staging", "plans"), { recursive: true });
  });

  afterEach(async () => {
    await rm(project, { recursive: true, force: true });
  });

  it("names only the record folders, never worktrees or saved evidence", async () => {
    const folders = (await expandRecordFolders(root, RECORD_FOLDERS)).map((folder) => folder.slice(root.length));
    expect(folders).toEqual(["", "/runs", "/runs/first", "/runs/first/run", "/staging", "/staging/plans"]);
  });

  it("reports a record in a run created after watching began, and ignores evidence", async () => {
    const batches: string[][] = [];
    const unwatch = await recordWatcher(silent).watchProject(project, (paths) => batches.push([...paths]));
    await writeFile(join(root, "runs", "first", "run", "evidence", "copy", "node_modules", "pkg", "index.js"), "x");
    await settle(400);
    // The watch may report the folders this test just made; saved evidence must never appear.
    expect(batches.flat().filter((path) => path.includes("evidence"))).toEqual([]);
    await mkdir(join(root, "runs", "second"));
    await settle(400);
    await writeFile(join(root, "runs", "second", "punch-list.md"), "# Punch List — second\n");
    await settle(400);
    await unwatch();
    expect(batches.flat()).toContain(".nightshift/runs/second/punch-list.md");
    expect(batches.flat().filter((path) => path.includes("evidence"))).toEqual([]);
  });
});
