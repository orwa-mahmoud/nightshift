import { type ChildProcess, execFile, spawn } from "node:child_process";
import { existsSync } from "node:fs";
import { mkdir, readFile, realpath, writeFile } from "node:fs/promises";
import { dirname, join } from "node:path";
import { promisify } from "node:util";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { HEALTH_PATHS, type LeftWorktreesResponse, type ProgramStopped, RUNNING_KINDS, type Running, type RunningResponse } from "../contracts/health.js";
import { SHIFT_ERROR_CODES, SHIFT_PATHS, type WorktreeChecks, type WorktreeChoice } from "../contracts/shifts.js";
import { writeList } from "./support/lists.js";
import { call, personEnv, pluginRoot, projectIdOf, registerProjects, removeFolder, type RunningServer, startServer, temporaryFolder } from "./support/server.js";

const run = promisify(execFile);
const LIST = `# Punch List — Light the hall

## Items

- [x] **1. Wire the lamp.** <!-- id: aa11 -->
`;
/** Says its port once it listens: a page, an API whose page is not at its front address, or bytes no browser shows. */
const PROGRAM = `const [kind, stubborn] = process.argv.slice(2);
const isPage = (url) => kind === "page" || url === "/ui/";
const server = kind !== "bytes"
  ? require("node:http").createServer(({ url }, answer) => answer.writeHead(isPage(url) ? 200 : 404, { "content-type": isPage(url) ? "text/html" : "application/json" }).end(isPage(url) ? "<h1>Hall</h1>" : "{}"))
  : require("node:net").createServer((socket) => socket.end("ready\\n"));
if (stubborn) process.on("SIGTERM", () => {});
server.listen(0, "127.0.0.1", () => console.log(server.address().port));
`;

describe("what runs from a shift's worktree, and what archiving does about it", () => {
  let root: string;
  let project: string;
  let worktree: string;
  let app: RunningServer;
  const started: ChildProcess[] = [];

  const git = (cwd: string, ...args: string[]) => run("git", ["-c", "user.name=B", "-c", "user.email=b@example.com", ...args], { cwd, env: personEnv({ HOME: root }) });
  const at = (path: string) => path.replace(":projectId", projectIdOf(project)).replace(":shiftId", "night");
  const read = async <T>(path: string): Promise<T> => (await (await call(app, at(path))).json()) as T;
  const running = async () => (await read<RunningResponse>(HEALTH_PATHS.running)).running;
  const stop = async (id: string, force?: boolean) => (await (await call(app, at(HEALTH_PATHS.running), { id, ...(force === undefined ? {} : { force }) })).json()) as ProgramStopped;
  const archive = (...worktrees: WorktreeChoice[]) => call(app, at(SHIFT_PATHS.file), worktrees.length === 0 ? {} : { worktrees });
  const start = (kind: "page" | "api" | "bytes", stubborn = false) =>
    new Promise<string>((resolve) => {
      const child = spawn(process.execPath, ["hall.cjs", kind, ...(stubborn ? ["stubborn"] : [])], { cwd: worktree, stdio: ["ignore", "pipe", "inherit"] });
      started.push(child);
      child.stdout.once("data", (port: Buffer) => { resolve(port.toString().trim()); });
    });
  const only = (all: readonly Running[]): Running => {
    const [one] = all;
    if (one === undefined || all.length !== 1) throw new Error(`one program, not ${JSON.stringify(all)}`);
    return one;
  };

  beforeEach(async () => {
    root = await realpath(await temporaryFolder("nightshift-running-"));
    project = join(root, "hall");
    const file = async (path: string, text: string) => {
      await mkdir(dirname(join(project, path)), { recursive: true });
      await writeFile(join(project, path), text);
    };
    await file(".gitignore", ".nightshift/\n.env\n");
    await file("hall.cjs", PROGRAM);
    await git(project, "init", "-q", "-b", "main");
    await git(project, "add", ".gitignore", "hall.cjs");
    await git(project, "commit", "-q", "-m", "start");
    await file(".nightshift/state-version", "5\n");
    await file(".nightshift/rules.json", await readFile(join(pluginRoot, "config/nightshift-rules-template.json"), "utf8"));
    await writeList(join(project, ".nightshift/shifts/night"), LIST);
    await file(".nightshift/shifts/night/runtime/.ended", "shiftId=abcdef0123456789\nshiftName=night\n");
    worktree = join(project, ".nightshift/worktrees/a1");
    await git(project, "worktree", "add", "-q", "-b", "feat/lamp", worktree);
    const { stdout: base } = await git(project, "rev-parse", "HEAD");
    await file(".nightshift/shifts/night/runtime/shift-worktree", `shift=abcdef0123456789\npath=${worktree}\nbranch=feat/lamp\ncheckout=${project}\nbase=${base.trim()}\n`);
    // Not merged anywhere: the branch alone holds it.
    await writeFile(join(worktree, "lamp.txt"), "on\n");
    await git(worktree, "add", "lamp.txt");
    await git(worktree, "commit", "-q", "-m", "Light the lamp");
    const config = await registerProjects(root, [project]);
    app = await startServer({ HOME: root, XDG_CONFIG_HOME: config, NIGHTSHIFT_PLUGIN_ROOT: pluginRoot });
  });

  afterEach(async () => {
    for (const child of started.splice(0)) child.kill("SIGKILL");
    await app.close();
    await removeFolder(root);
  });

  it("lets a clean worktree go with the archive once its branch holds every commit, merged or not", async () => {
    expect(await read<WorktreeChecks>(SHIFT_PATHS.worktreeChecks)).toMatchObject({ goes: true, worktrees: [{ path: worktree, branch: "feat/lamp", stays: null, commits: [], loss: { files: [] } }] });
    expect((await archive()).status).toBe(200);
    expect(existsSync(worktree)).toBe(false);
    expect((await git(project, "log", "-1", "--format=%s", "feat/lamp")).stdout.trim()).toBe("Light the lamp");
  });

  it("keeps a clean worktree the person chose to keep, which can be removed afterwards", async () => {
    expect((await archive({ path: worktree, stays: true })).status).toBe(200);
    expect(existsSync(worktree)).toBe(true);
    const { worktrees } = await read<LeftWorktreesResponse>(HEALTH_PATHS.worktrees);
    expect(worktrees).toMatchObject([{ path: worktree, archived: true, stays: null }]);
    expect((await call(app, at(HEALTH_PATHS.worktrees), { path: worktree })).status).toBe(200);
    expect(existsSync(worktree)).toBe(false);
  });

  it("names the files and commits only the worktree holds, keeps it without a word about them, and lets it go once each was agreed to", async () => {
    await git(worktree, "checkout", "-q", "--detach");
    await writeFile(join(worktree, "stray.txt"), "alone\n");
    await git(worktree, "add", "stray.txt");
    await git(worktree, "commit", "-q", "-m", "Leave a stray");
    await git(worktree, "checkout", "-q", "feat/lamp");
    await writeFile(join(worktree, ".env"), "KEY=1\n");
    await writeFile(join(worktree, "notes.md"), "mine\n");
    const [check] = (await read<WorktreeChecks>(SHIFT_PATHS.worktreeChecks)).worktrees;
    expect(check).toMatchObject({ stays: null, commits: [{ subject: "Leave a stray" }] });
    expect(check?.loss?.files.toSorted()).toEqual([".env", "notes.md"]);
    const [stray] = check?.commits ?? [];
    const filed = await archive({ path: worktree, stays: false, commits: [stray?.commit ?? ""], approval: check?.loss?.approval ?? "" });
    expect([filed.status, app.log()]).toEqual([200, app.log()]);
    expect(existsSync(worktree)).toBe(false);
    expect((await git(project, "log", "-1", "--format=%s", `kept-${stray?.short ?? ""}`)).stdout.trim()).toBe("Leave a stray");
  });

  it("keeps a worktree with a private file when nothing was said about it", async () => {
    await writeFile(join(worktree, ".env"), "KEY=1\n");
    expect((await archive()).status).toBe(200);
    expect(await readFile(join(worktree, ".env"), "utf8")).toBe("KEY=1\n");
  });

  // Windows does not tell which folder another process works in.
  describe.skipIf(process.platform === "win32")("with a program running from it", () => {
    it("names it with its address, opens only a page, and shuts it down", async () => {
      const port = await start("page");
      const page = only(await running());
      expect(page).toMatchObject({ kind: RUNNING_KINDS.program, name: "hall.cjs", worktree, shiftId: "night", addresses: [{ at: `127.0.0.1:${port}`, url: `http://127.0.0.1:${port}/` }] });
      expect(await stop(page.id)).toEqual({ refused: null, running: [] });
      const bytes = await start("bytes");
      expect(only(await running()).addresses).toEqual([{ at: `127.0.0.1:${bytes}`, url: null }]);
    });

    it("opens the page of a server that has none at its front address", async () => {
      const port = await start("api");
      expect(only(await running()).addresses).toEqual([{ at: `127.0.0.1:${port}`, url: `http://127.0.0.1:${port}/ui/` }]);
    });

    it("says that one did not close, and ends it only with force", async () => {
      await start("page", true);
      const { id } = only(await running());
      expect(await stop(id)).toMatchObject({ refused: id, running: [{ id }] });
      expect(await stop(id, true)).toEqual({ refused: null, running: [] });
    }, 30_000);

    it("shuts it down before the archive when that was chosen, and moves nothing while it still runs", async () => {
      await start("page", true);
      const stubborn = only(await running());
      const refused = await archive({ path: worktree, stays: false, programs: [stubborn.id] });
      expect([refused.status, await refused.json()]).toEqual([409, { error: SHIFT_ERROR_CODES.programStays, detail: "hall.cjs" }]);
      expect(existsSync(join(project, ".nightshift/shifts/night"))).toBe(true);
      await stop(stubborn.id, true);
      await start("page");
      expect((await archive({ path: worktree, stays: false, programs: [only(await running()).id] })).status).toBe(200);
      expect(existsSync(worktree)).toBe(false);
    }, 40_000);

    it("leaves it running and the folder there when nothing was chosen, and lists it under the archived shift", async () => {
      await start("page");
      expect((await archive()).status).toBe(200);
      expect(existsSync(worktree)).toBe(true);
      expect(only(await running())).toMatchObject({ name: "hall.cjs", shiftId: "night~night" });
      expect((await read<LeftWorktreesResponse>(HEALTH_PATHS.worktrees)).worktrees).toMatchObject([{ stays: "inUse" }]);
    });
  });
});
