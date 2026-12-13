import { execFile } from "node:child_process";
import { cp, mkdir, mkdtemp, readFile, realpath, rm, stat, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { promisify } from "node:util";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { AUTH, HTTP_STATUS } from "../contracts/api.js";
import { PERSON_CLICK_HEADER } from "../contracts/delegation.js";
import type { PromoteAnswer, Room, SharingChangeAnswer, SharingState } from "../contracts/sharing.js";
import { FOLLOW_CATEGORY, SHARING_CATEGORIES, SHARING_PATHS } from "../contracts/sharing.js";
import { pluginRoot, projectIdOf, type RunningServer, startServer } from "./support/server.js";

const harbor = fileURLToPath(new URL("../fixtures/harbor", import.meta.url));
const run = promisify(execFile);
const BLOCK_BEGIN = "# nightshift sharing — begin";

describe("sharing and the room from the app", () => {
  let root: string;
  let project: string;
  let app: RunningServer;
  const git = (...args: string[]) => run("git", ["-c", "user.name=Test", "-c", "user.email=test@example.invalid", ...args], { cwd: project });
  const path = (template: string) => template.replace(":projectId", projectIdOf(project));
  const send = (template: string, method: string, body?: unknown, extra: Record<string, string> = {}) =>
    fetch(`${app.url}${path(template)}`, { method, headers: { [AUTH.headerName]: app.key, "content-type": "application/json", ...extra }, ...(body === undefined ? {} : { body: JSON.stringify(body) }) });
  const byPerson = { [PERSON_CLICK_HEADER]: "1", "sec-fetch-site": "same-origin" };
  const exists = (file: string) => stat(file).then(() => true, () => false);

  beforeEach(async () => {
    root = await mkdtemp(join(tmpdir(), "nightshift-sharing-"));
    project = join(root, "harbor");
    await cp(harbor, project, { recursive: true });
    await mkdir(join(project, ".nightshift", "runs", "night", "run", "evidence"), { recursive: true });
    await writeFile(join(project, ".nightshift", "runs", "night", "run", "evidence", "pier.png"), "png\n");
    await git("init", "-q");
    await git("add", "-A");
    await git("commit", "-q", "-m", "records");
    const config = join(root, "config");
    await mkdir(join(config, "nightshift"), { recursive: true });
    await writeFile(join(config, "nightshift", "projects.md"), `${project}\n`);
    app = await startServer({ HOME: root, XDG_CONFIG_HOME: config, NIGHTSHIFT_PLUGIN_ROOT: pluginRoot });
  });

  afterEach(async () => {
    await app.close();
    await rm(root, { recursive: true, force: true });
  });

  it("reads the sharing, previews a change, and applies it only on the person's click without staging", async () => {
    const read = await send(SHARING_PATHS.sharing, "GET");
    expect(read.status, app.log()).toBe(HTTP_STATUS.ok);
    const state = (await read.json()) as SharingState;
    expect(state.categories.map((c) => c.category)).toEqual([...SHARING_CATEGORIES]);
    expect(state.repository).not.toBeNull();

    const change = { set: [{ target: "evidence", choice: "shared" }], apply: false };
    const preview = (await (await send(SHARING_PATHS.change, "POST", change)).json()) as SharingChangeAnswer;
    expect(preview.applied).toBe(false);
    expect(preview.sharing).toEqual(["runs/night/run/evidence/pier.png"]);
    const ignore = join(project, ".nightshift", ".gitignore");
    const before = await readFile(ignore, "utf8");

    const unclicked = await send(SHARING_PATHS.change, "POST", { ...change, apply: true });
    expect(unclicked.status).toBe(HTTP_STATUS.forbidden);
    expect(await readFile(ignore, "utf8")).toBe(before);

    const applied = await send(SHARING_PATHS.change, "POST", { ...change, apply: true }, byPerson);
    expect(applied.status, app.log()).toBe(HTTP_STATUS.ok);
    expect(((await applied.json()) as SharingChangeAnswer).applied).toBe(true);
    const after = await readFile(ignore, "utf8");
    expect(after.startsWith(before)).toBe(true);
    expect(after).toContain(BLOCK_BEGIN);
    expect((await git("diff", "--cached", "--name-only")).stdout).toBe("");

    const refused = await send(SHARING_PATHS.change, "POST", { set: [{ target: "plans", choice: FOLLOW_CATEGORY }], apply: false });
    expect(refused.status).toBe(HTTP_STATUS.badRequest);
  });

  it("accepts pulled instructions into the room, gives the room its history and previews a promotion", async () => {
    const pulled = (await (await send(SHARING_PATHS.sharing, "GET")).json()) as SharingState;
    expect(pulled.pulled.length).toBeGreaterThan(0);
    expect((await send(SHARING_PATHS.accept, "POST", { paths: [] })).status).toBe(HTTP_STATUS.forbidden);
    const accepted = await send(SHARING_PATHS.accept, "POST", { paths: [] }, byPerson);
    expect(accepted.status, app.log()).toBe(HTTP_STATUS.ok);
    expect(((await accepted.json()) as SharingState).pulled).toEqual([]);

    const room = (await (await send(SHARING_PATHS.room, "GET")).json()) as Room;
    expect(room.path.startsWith(project)).toBe(false);
    const history = await send(SHARING_PATHS.roomHistory, "POST", undefined, byPerson);
    expect(history.status, app.log()).toBe(HTTP_STATUS.ok);
    expect(((await history.json()) as Room).history).toBe(true);

    await writeFile(join(room.path, "idea.md"), "# Idea\n");
    const promote = await send(SHARING_PATHS.promote, "POST", { path: "idea.md", apply: false });
    expect(promote.status, app.log()).toBe(HTTP_STATUS.ok);
    const answer = (await promote.json()) as PromoteAnswer;
    expect(answer.applied).toBe(false);
    expect(answer.to).toBe(join(await realpath(project), ".nightshift", "idea.md"));
    expect(await exists(answer.to)).toBe(false);
  });
});
