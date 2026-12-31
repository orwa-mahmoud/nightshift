import { execFile } from "node:child_process";
import { cp, mkdir, readdir, readFile, realpath, stat, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { promisify } from "node:util";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { AUTH } from "../contracts/api.js";
import { type BuildCleared, HEALTH_PATHS, type ProjectStorage } from "../contracts/health.js";
import { coreBinary, nsChildEnv, personEnv, pluginRoot, projectIdOf, registerProjects, removeFolder, startServer, temporaryFolder, type RunningServer } from "./support/server.js";

const run = promisify(execFile);
const harbor = fileURLToPath(new URL("../fixtures/harbor", import.meta.url));
const MEGABYTE = 1_000_000;
const PATIENCE = { timeout: 20_000, interval: 200 };

describe("a project's storage from the app", () => {
  let root: string;
  let project: string;
  let worktree: string;
  let app: RunningServer;
  const exists = (file: string) => stat(file).then(() => true, () => false);
  const send = async <T,>(body?: unknown): Promise<T> => {
    const answer = await fetch(`${app.url}${HEALTH_PATHS.storage.replace(":projectId", projectIdOf(project))}`, {
      method: body === undefined ? "GET" : "POST",
      headers: { [AUTH.headerName]: app.key, "content-type": "application/json" },
      ...(body === undefined ? {} : { body: JSON.stringify(body) }),
    });
    expect(answer.status, app.log()).toBe(200);
    return (await answer.json()) as T;
  };
  const measured = () =>
    vi.waitFor(async () => {
      const storage = await send<ProjectStorage>();
      if (storage.parts === null || storage.due) throw new Error(`not measured yet: ${JSON.stringify(storage)}`);
      return { ...storage, parts: storage.parts };
    }, PATIENCE);

  beforeEach(async () => {
    root = await realpath(await temporaryFolder("nightshift-storage-"));
    project = join(root, "harbor");
    await cp(harbor, project, { recursive: true });
    const env = personEnv({ HOME: root });
    const git = (...args: string[]) => run("git", ["-c", "user.name=B", "-c", "user.email=b@example.com", ...args], { cwd: project, env });
    await writeFile(join(project, ".gitignore"), ".nightshift/\ntarget/\n");
    await writeFile(join(project, "Cargo.toml"), "[package]\nname = \"harbor\"\n");
    await git("init", "-q", "-b", "main");
    await git("add", ".gitignore", "Cargo.toml");
    await git("commit", "-q", "-m", "start");
    worktree = join(project, ".nightshift/worktrees/a1");
    await git("worktree", "add", "-q", "-b", "night", worktree);
    const [shift = ""] = await readdir(join(project, ".nightshift/shifts"));
    const runtime = join(project, ".nightshift/shifts", shift, "runtime");
    await mkdir(runtime, { recursive: true });
    await writeFile(join(runtime, "shift-worktree"), `path=${worktree}\nbranch=night\ncheckout=${project}\n`);
    await mkdir(join(worktree, "target/debug"), { recursive: true });
    await mkdir(join(worktree, "target/evidence"), { recursive: true });
    await writeFile(join(worktree, "target/debug/app.o"), Buffer.alloc(6 * MEGABYTE, 1));
    await writeFile(join(worktree, "target/evidence/login.png"), "a picture");
    const rules = JSON.parse(await readFile(join(project, ".nightshift/rules.json"), "utf8")) as Record<string, unknown>;
    rules.disk = { warnAt: 2, alertAt: 5 };
    await writeFile(join(project, ".nightshift/rules.json"), `${JSON.stringify(rules, null, 2)}\n`);
    const config = await registerProjects(root, [project]);
    app = await startServer({ HOME: root, XDG_CONFIG_HOME: config, NIGHTSHIFT_PLUGIN_ROOT: pluginRoot });
  });

  afterEach(async () => {
    await app.close();
    await removeFolder(root);
  });

  it("is red over its limit, and clearing build output frees what it named and leaves the evidence", async () => {
    const before = await measured();
    const [tree] = before.trees;
    expect(before.colour).toBe("alert");
    expect(before.parts.worktrees + before.parts.build + before.parts.logs + before.parts.records).toBe(before.bytes);
    expect(tree?.build).toBeGreaterThanOrEqual(6 * MEGABYTE);

    expect(tree?.standing).toBe("atWork");
    expect(await send<BuildCleared>({ path: tree?.path })).toEqual({ stays: "inUse", freed: { least: 0, most: 0 }, removed: 0, kept: [], failed: [] });
    expect(await exists(join(worktree, "target/debug/app.o"))).toBe(true);
    await run(coreBinary(), ["stop-shift", "--project", project], { env: personEnv({ ...nsChildEnv(), HOME: root, NIGHTSHIFT_PLUGIN_ROOT: pluginRoot }) });

    const cleared = await send<BuildCleared>({ path: tree?.path });

    // A disk that cannot tell who else holds a file gives a most, one that can the exact figure.
    expect(cleared.freed.most).toBe(tree?.build);
    expect(cleared).toMatchObject({ stays: null, kept: ["target/evidence/login.png"], failed: [] });
    expect(await exists(join(worktree, "target/debug"))).toBe(false);
    expect(await exists(join(worktree, "target/evidence/login.png"))).toBe(true);
    const after = await measured();
    expect(after).toMatchObject({ colour: "none", parts: { build: 0, worktrees: before.parts.worktrees } });
  });
});
