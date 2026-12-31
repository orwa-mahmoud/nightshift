import { execFile } from "node:child_process";
import { chmod, cp, mkdir, readdir, readFile, realpath, rename, rm, stat, writeFile } from "node:fs/promises";
import { dirname, join, relative, sep } from "node:path";
import { fileURLToPath } from "node:url";
import { promisify } from "node:util";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { API_PATHS, AUTH, ERROR_CODES, HTTP_STATUS } from "../contracts/api.js";
import { PERSON_CLICK_HEADER } from "../contracts/delegation.js";
import type { ProjectsResponse } from "../contracts/projects.js";
import type { ProjectRemoval, PurgeRefused, PurgeResponse } from "../contracts/removal.js";
import { PURGE_REFUSALS, REMOVAL_PATHS, REMOVAL_WHY_NOT } from "../contracts/removal.js";
import { call, coreBinary, isPassing, nsChildEnv, personEnv, pluginRoot, projectIdOf, registerProjects, removeFolder, startServer, temporaryFolder, type RunningServer } from "./support/server.js";
import { CONTRACT } from "./support/lists.js";

const harbor = fileURLToPath(new URL("../fixtures/harbor", import.meta.url));
/** What the sample project's shift leaves while it is at work. */
const AT_WORK = ".nightshift/shifts/tidy-logs/runtime/.shift-armed";
const LINK = ".nightshift-link";
/** What the app sends with the person's own click, and nothing else can. */
const BY_PERSON = { [PERSON_CLICK_HEADER]: "1", "sec-fetch-site": "same-origin" };
const run = promisify(execFile);

/** The folder at `path` as the app names it. */
const shown = (path: string) => path.split(sep).join("/");
const exists = (path: string) => stat(path).then(() => true, () => false);
const git = (cwd: string, ...args: string[]) => run("git", ["-c", "user.name=Test", "-c", "user.email=test@example.invalid", ...args], { cwd });
const lines = async (cwd: string, ...args: string[]) => (await git(cwd, ...args)).stdout.split("\n").filter((line) => line !== "");
/** Every file and folder under `folder`, Git's own and what is there for a moment only left out. */
const everything = async (folder: string): Promise<string[]> => {
  const out: string[] = [];
  const walk = async (dir: string): Promise<void> => {
    for (const entry of await readdir(dir, { withFileTypes: true })) {
      if (entry.name === ".git" || isPassing(entry.name)) continue;
      const path = join(dir, entry.name);
      out.push(shown(relative(folder, path)));
      if (entry.isDirectory()) await walk(path);
    }
  };
  await walk(folder);
  return out.sort();
};

describe("deleting a project's Nightshift files from the app", () => {
  let root: string;
  let project: string;
  let records: string;
  let config: string;
  let app: RunningServer;

  const start = async (...projects: string[]) => {
    config = await registerProjects(root, projects);
    app = await startServer({ HOME: root, XDG_CONFIG_HOME: config, NIGHTSHIFT_PLUGIN_ROOT: pluginRoot });
  };
  const listed = async () => ((await (await call(app, API_PATHS.projects)).json()) as ProjectsResponse).projects.map((one) => one.path);
  const removal = async (of = project): Promise<ProjectRemoval> => {
    const answer = await call(app, REMOVAL_PATHS.removal.replace(":projectId", projectIdOf(of)));
    expect(answer.status, app.log()).toBe(HTTP_STATUS.ok);
    return (await answer.json()) as ProjectRemoval;
  };
  const purge = (folder: string, headers: Record<string, string> = BY_PERSON, of = project) =>
    fetch(`${app.url}${REMOVAL_PATHS.purge}`, {
      method: "POST",
      headers: { [AUTH.headerName]: app.key, "content-type": "application/json", ...headers },
      body: JSON.stringify({ projectId: projectIdOf(of), records: folder }),
    });
  const purged = async (folder: string, of = project): Promise<PurgeResponse> => {
    const answer = await purge(folder, BY_PERSON, of);
    expect(answer.status, app.log()).toBe(HTTP_STATUS.ok);
    return (await answer.json()) as PurgeResponse;
  };
  /** The answer to a purge that must be refused, with every file still there. */
  const refused = async (folder: string): Promise<PurgeRefused> => {
    const before = await everything(root);
    const answer = await purge(folder);
    expect(answer.status, app.log()).toBe(HTTP_STATUS.conflict);
    expect(await everything(root)).toEqual(expect.arrayContaining(before));
    expect(await listed()).toContain(project);
    return (await answer.json()) as PurgeRefused;
  };
  /** A project at `folder`: a repository with a file of its own, records out of Git, and no shift at work. */
  const sample = async (folder: string) => {
    await cp(harbor, folder, { recursive: true });
    await rm(join(folder, AT_WORK));
    await writeFile(join(folder, ".gitignore"), ".nightshift/\n");
    await writeFile(join(folder, "code.txt"), "the project's own\n");
    await git(folder, "init", "-q", "-b", "main");
    await git(folder, "add", "-A");
    await git(folder, "commit", "-q", "-m", "start");
  };

  beforeEach(async () => {
    root = await realpath(await temporaryFolder("nightshift-removal-"));
    project = join(root, "harbor");
    records = shown(join(project, ".nightshift"));
    await sample(project);
  });

  afterEach(async () => {
    await app.close();
    await removeFolder(root);
  });

  it("says what goes, and deletes it and takes the project off the list on the person's own click alone", async () => {
    await start(project);
    const told = await removal();
    expect(told).toMatchObject({ records, whyNot: null, usedBy: [], folders: [], shared: false, atWork: [], unsaved: [], kept: [] });
    expect(told.counts).toMatchObject({ shifts: 1, archived: 1, plans: 2 });

    const unclicked = await purge(records, {});
    expect(unclicked.status).toBe(HTTP_STATUS.forbidden);
    expect(await unclicked.json()).toMatchObject({ error: ERROR_CODES.forbiddenOrigin });
    expect(await exists(join(project, ".nightshift", "state-version"))).toBe(true);
    expect(await listed()).toEqual([project]);

    expect(await purged(records)).toEqual({ deleted: records, kept: [], left: [] });
    expect(await everything(project)).toEqual([".gitignore", "code.txt"]);
    expect(await listed()).toEqual([]);
    expect((await purge(records)).status).toBe(HTTP_STATUS.notFound);
  });

  it("deletes nothing while a shift is at work, and names it", async () => {
    await writeFile(join(project, AT_WORK), "");
    await start(project);
    expect((await removal()).atWork).toMatchObject([{ id: "tidy-logs" }]);
    const answer = await refused(records);
    expect(answer).toMatchObject({ error: ERROR_CODES.nsRefused, why: PURGE_REFUSALS.atWork, removal: { records, atWork: [{ id: "tidy-logs" }] } });
  });

  it("deletes nothing but the folder the person was shown", async () => {
    await start(project);
    for (const folder of [project, root, shown(join(project, ".nightshift", "plans")), shown(join(root, "other"))]) {
      expect(await refused(folder), folder).toMatchObject({ why: PURGE_REFUSALS.changed, removal: { records } });
    }
    // The records went to another folder after the person read what a delete would take.
    const elsewhere = join(root, "kept", "harbor");
    await mkdir(dirname(elsewhere), { recursive: true });
    await rename(join(project, ".nightshift"), elsewhere);
    await writeFile(join(project, LINK), `${elsewhere}\n`);
    expect(await refused(records)).toMatchObject({ why: PURGE_REFUSALS.changed, removal: { records: shown(elsewhere) } });
  });

  it("leaves records that another project keeps its own in, and names that project", async () => {
    const [kept, web] = [join(root, "kept", "both"), join(root, "web")];
    await mkdir(dirname(kept), { recursive: true });
    await rename(join(project, ".nightshift"), kept);
    await mkdir(web);
    for (const one of [project, web]) await writeFile(join(one, LINK), `${kept}\n`);
    await start(project, web);
    const told = await removal();
    expect(told).toMatchObject({ records: null, whyNot: REMOVAL_WHY_NOT.usedByOthers, usedBy: [{ name: "web", path: shown(web) }] });
    expect(await refused(shown(kept))).toMatchObject({ why: PURGE_REFUSALS.changed, removal: { whyNot: REMOVAL_WHY_NOT.usedByOthers } });
  });

  it("deletes what the command deletes, keeps every branch and leaves Git no worktree that is gone", async () => {
    const twin = join(root, "twin");
    await sample(twin);
    for (const [one, branch] of [[project, "shift/in-app"], [twin, "shift/in-command"]] as const) {
      const worktree = join(one, ".nightshift", "worktrees", "night", "main");
      await git(one, "worktree", "add", "-q", "-b", branch, worktree);
      await writeFile(join(worktree, "code.txt"), "not committed\n");
    }
    await start(project, twin);
    const { unsaved } = await removal();
    expect(unsaved).toEqual([{ branch: "shift/in-app", path: shown(join(project, ".nightshift", "worktrees", "night", "main")) }]);

    expect((await purged(records)).left).toEqual([]);
    const env = personEnv({ ...nsChildEnv(), HOME: root, XDG_CONFIG_HOME: config, NIGHTSHIFT_PLUGIN_ROOT: pluginRoot });
    await run(coreBinary(), ["purge-workspace", "--project", twin, "--confirm-path", join(twin, ".nightshift")], { env });
    expect(await everything(project)).toEqual([".gitignore", "code.txt"]);
    expect(await everything(twin)).toEqual(await everything(project));
    for (const [one, branch] of [[project, "shift/in-app"], [twin, "shift/in-command"]] as const) {
      expect((await lines(one, "worktree", "list", "--porcelain")).filter((line) => line.startsWith("worktree "))).toHaveLength(1);
      expect(await lines(one, "branch", "--format=%(refname:short)")).toEqual(["main", branch]);
    }
  });

  it("names a repository in the records whose commits are nowhere else", async () => {
    const [copy, remote] = [join(project, ".nightshift", "tries", "copy"), join(root, "remote.git")];
    await git(root, "init", "-q", "--bare", remote);
    await git(root, "clone", "-q", project, copy);
    await git(copy, "commit", "-q", "--allow-empty", "-m", "Only here");
    await start(project);
    const branch = (await lines(copy, "branch", "--show-current"))[0];
    expect((await removal()).unsaved).toEqual([{ branch, path: shown(copy) }]);
    await git(copy, "remote", "set-url", "origin", remote);
    await git(copy, "push", "-q", "origin", "HEAD");
    expect((await removal()).unsaved).toEqual([]);
  });

  // Windows lets a folder's owner delete what is in it whatever its mode says.
  it.skipIf(process.platform === "win32")("says what is left of a delete that was cut short, and finishes it when asked again", async () => {
    await start(project);
    const held = join(project, ".nightshift", "plans", "label-the-folders");
    await chmod(held, 0o500);
    try {
      expect(await purged(records)).toMatchObject({ deleted: records, left: [shown(held)] });
    } finally {
      await chmod(held, 0o700);
    }
    expect(await exists(join(held, CONTRACT))).toBe(true);
    expect(await listed()).toEqual([project]);
    expect((await removal()).records).toBe(records);

    expect(await purged(records)).toEqual({ deleted: records, kept: [], left: [] });
    expect(await exists(join(project, ".nightshift"))).toBe(false);
    expect(await listed()).toEqual([]);
    expect(await readFile(join(project, "code.txt"), "utf8")).toBe("the project's own\n");
  });
});
