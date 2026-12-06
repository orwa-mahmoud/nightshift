import { execFileSync } from "node:child_process";
import { mkdtemp, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { runBranchOf } from "../domain/runs/branch.js";
import { gitDiffReader } from "./git-diff.js";

describe("a run's branch and what it changed", () => {
  let repo: string;
  const git = (...args: string[]) => execFileSync("git", ["-C", repo, ...args], { encoding: "utf8" }).trim();

  beforeEach(async () => {
    repo = await mkdtemp(join(tmpdir(), "nightshift-diff-"));
    git("init", "-q", "-b", "main");
    git("config", "user.email", "test@example.test");
    git("config", "user.name", "Test");
    await writeFile(join(repo, "notes.md"), "one\n");
    git("add", "notes.md");
    git("commit", "-q", "-m", "start");
    git("switch", "-q", "-c", "shift/tidy-logs");
    await writeFile(join(repo, "notes.md"), "one\ntwo\n");
    git("commit", "-q", "-am", "add a line");
    git("switch", "-q", "main");
  });

  afterEach(async () => {
    await rm(repo, { recursive: true, force: true });
  });

  it("reads the branch from a worktree record, or from a filed run's branch file", () => {
    expect(runBranchOf("path=/w\nbranch=shift/x\nbase=abc123\ncheckout=/repo\n", null)).toEqual({ branch: "shift/x", base: "abc123", checkout: "/repo" });
    expect(runBranchOf(null, "shift/export-notes\n")).toEqual({ branch: "shift/export-notes", base: null, checkout: null });
    expect(runBranchOf(null, null)).toBeNull();
  });

  it("shows what the branch changed since it left the checkout's history", async () => {
    const base = await gitDiffReader.mergeBase(repo, "shift/tidy-logs");
    expect(base).toBe(git("rev-parse", "main"));
    const read = await gitDiffReader.diff(repo, base, "shift/tidy-logs");
    expect(read.stat).toContain("notes.md");
    expect(read.patch).toContain("+two");
    expect(read.truncated).toBe(false);
  });

  it("says which branch Git could not find", async () => {
    await expect(gitDiffReader.mergeBase(repo, "shift/gone")).rejects.toThrow(/merge-base HEAD shift\/gone failed/);
  });
});
