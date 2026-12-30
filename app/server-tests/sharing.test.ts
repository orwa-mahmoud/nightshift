import { execFile } from "node:child_process";
import { cp, mkdir, readFile, realpath, stat, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { promisify } from "node:util";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { AUTH, HTTP_STATUS } from "../contracts/api.js";
import { PERSON_CLICK_HEADER } from "../contracts/delegation.js";
import type { CleaningAnswer, ConversationWays, PromoteAnswer, Room, SharingChangeAnswer, SharingState } from "../contracts/sharing.js";
import { FOLLOW_CATEGORY, SHARING_CATEGORIES, SHARING_PATHS } from "../contracts/sharing.js";
import { pluginRoot, projectIdOf, registerProjects, removeFolder, startServer, temporaryFolder, type RunningServer } from "./support/server.js";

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
    root = await temporaryFolder("nightshift-sharing-");
    project = join(root, "harbor");
    await cp(harbor, project, { recursive: true });
    await mkdir(join(project, ".nightshift", "shifts", "night", "runtime", "evidence"), { recursive: true });
    await writeFile(join(project, ".nightshift", "shifts", "night", "runtime", "evidence", "pier.png"), "png\n");
    await git("init", "-q");
    await git("add", "-A");
    await git("commit", "-q", "-m", "records");
    const config = await registerProjects(root, [project]);
    app = await startServer({ HOME: root, XDG_CONFIG_HOME: config, NIGHTSHIFT_PLUGIN_ROOT: pluginRoot });
  });

  afterEach(async () => {
    await app.close();
    await removeFolder(root);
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
    expect(preview.sharing).toEqual(["shifts/night/runtime/evidence/pier.png"]);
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

  it("cleans the records the person chose, and still opens the conversation one of them named", async () => {
    const id = "5c0e8a1f-6a2b-4c3d-9e4f-0a1b2c3d4e5f";
    const receipts = join(project, ".nightshift", "shifts", "night", "receipts");
    const receipt = join(receipts, "01-pier.md");
    await mkdir(receipts);
    await writeFile(receipt, `# Pier\n\nRead ${join(project, "README.md")}. The conversation: claude --resume ${id}\n`);
    const named = ((await (await send(SHARING_PATHS.sharing, "GET")).json()) as SharingState).naming.find((one) => one.path === "shifts/night/receipts/01-pier.md");
    expect(named, app.log()).toMatchObject({ paths: true, conversations: 1, fixed: null });

    const cleaning = { paths: [named?.path] };
    expect((await send(SHARING_PATHS.clean, "POST", cleaning)).status).toBe(HTTP_STATUS.forbidden);
    expect(await readFile(receipt, "utf8")).toContain(id);

    const cleaned = await send(SHARING_PATHS.clean, "POST", cleaning, byPerson);
    expect(cleaned.status, app.log()).toBe(HTTP_STATUS.ok);
    expect(((await cleaned.json()) as CleaningAnswer).cleaning).toHaveLength(1);
    expect(await readFile(receipt, "utf8")).toBe("# Pier\n\nRead README.md. The conversation: ns conversation 5c0e8a1f\n");

    const opened = await send(SHARING_PATHS.conversation.replace(":label", "5c0e8a1f"), "GET");
    expect(opened.status, app.log()).toBe(HTTP_STATUS.ok);
    expect(((await opened.json()) as ConversationWays).agents[0]?.ways[0]).toBe(`claude --resume ${id}`);
  });

  it("lists a receipt that seems to hold a secret, and cleans it only on the person's click", async () => {
    const key = ["sk", "abcdefghijklmnopqrstuv"].join("-");
    const password = "not-a-real-password";
    const receipts = join(project, ".nightshift", "shifts", "night", "receipts");
    const receipt = join(receipts, "01-pier.md");
    const text = `# Pier\n\npassword=${password}\nkey ${key}\nThe rest stays.\n`;
    await mkdir(receipts);
    await writeFile(receipt, text);
    const body = await (await send(SHARING_PATHS.sharing, "GET")).text();
    expect(body, app.log()).not.toContain(password);
    expect(body).not.toContain(key);
    const listed = (JSON.parse(body) as SharingState).secrets.find((one) => one.path === "shifts/night/receipts/01-pier.md");
    expect(listed, app.log()).toMatchObject({
      finds: [
        { kind: "password", line: 3 },
        { kind: "key", line: 4 },
      ],
      fixed: null,
    });

    const cleaning = { paths: [listed?.path] };
    expect((await send(SHARING_PATHS.clean, "POST", cleaning)).status).toBe(HTTP_STATUS.forbidden);
    expect(await readFile(receipt, "utf8")).toBe(text);

    const cleaned = await send(SHARING_PATHS.clean, "POST", cleaning, byPerson);
    expect(cleaned.status, app.log()).toBe(HTTP_STATUS.ok);
    expect(((await cleaned.json()) as CleaningAnswer).secrets).toHaveLength(1);
    const next = await readFile(receipt, "utf8");
    expect(next).not.toContain(password);
    expect(next).not.toContain(key);
    expect(next).toContain("# Pier");
    expect(next).toContain("The rest stays.");
  });

  /** A teammate's change of the rules, pulled into the project. */
  const pullFromTeammate = async () => {
    const theirs = join(root, "teammate");
    const as = ["-c", "user.name=Mira", "-c", "user.email=mira@example.invalid", "-C", theirs];
    await git("clone", "-q", project, theirs);
    const rules = join(theirs, ".nightshift", "rules.json");
    await writeFile(rules, JSON.stringify({ ...(JSON.parse(await readFile(rules, "utf8")) as object), watchMinutes: 25 }));
    await git(...as, "commit", "-q", "-am", "Look every 25 minutes");
    await git("pull", "-q", "--ff-only", theirs, "HEAD");
  };

  it("lists the instructions a pull changed, gives the room its history and previews a promotion", async () => {
    await pullFromTeammate();
    const pulled = (await (await send(SHARING_PATHS.sharing, "GET")).json()) as SharingState;
    expect(pulled.pulled.map((one) => one.path)).toContain("rules.json");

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
