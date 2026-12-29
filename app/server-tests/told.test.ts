import { mkdir, readdir, readFile, symlink, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import type { ErrorBody } from "../contracts/api.js";
import { AUTH, ERROR_CODES } from "../contracts/api.js";
import type { ChatSessionSummary } from "../contracts/chat.js";
import { CHAT_PATHS } from "../contracts/chat.js";
import type { MemoriesResponse, ToldFile, ToldResponse } from "../contracts/told.js";
import { TOLD_FILE_PARAM, TOLD_LOCKS, TOLD_PATHS, TOLD_STANDINGS } from "../contracts/told.js";
import { call, fakeAgentPath, pluginRoot, removeFolder, startServer, temporaryFolder, type RunningServer } from "./support/server.js";

const TEA = "---\nname: tea\ndescription: The person drinks tea.\n---\n\nTea, never coffee.\n";

describe("what an agent is told, and its saved memories", () => {
  let root: string;
  let memory: string;
  let app: RunningServer;

  const json = async <T>(answer: Promise<Response>): Promise<T> => (await (await answer).json()) as T;
  const at = (path: string) => `${TOLD_PATHS.file}?${TOLD_FILE_PARAM}=${encodeURIComponent(path)}`;
  const send = (method: string, path: string, body?: unknown) =>
    fetch(`${app.url}${path}`, { method, headers: { [AUTH.headerName]: app.key, "content-type": "application/json" }, ...(body === undefined ? {} : { body: JSON.stringify(body) }) });
  const memories = async () => (await json<MemoriesResponse>(call(app, TOLD_PATHS.memories))).memories;

  beforeEach(async () => {
    root = await temporaryFolder("nightshift-told-");
    const project = join(root, ".claude", "projects", "-work-lamp");
    memory = join(project, "memory");
    await mkdir(memory, { recursive: true });
    await writeFile(join(project, "s1.jsonl"), `${JSON.stringify({ type: "user", cwd: "/work/lamp" })}\n`);
    await writeFile(join(memory, "MEMORY.md"), "# Memory\n- [Tea](tea.md) — drinks\n- [Tests](tests.md) — style\n");
    await writeFile(join(memory, "tea.md"), TEA);
    await writeFile(join(memory, "tests.md"), "Keep tests short.\n");
    await mkdir(join(root, ".codex", "memories"), { recursive: true });
    await writeFile(join(root, ".codex", "memories", "summary.md"), "Made by Codex.\n");
    await mkdir(join(root, ".claude", "skills", "ideas"), { recursive: true });
    await writeFile(join(root, ".claude", "skills", "ideas", "SKILL.md"), "---\nname: ideas\ndescription: Work out ideas.\n---\n\nAsk first.\n");
    await writeFile(join(root, "shared.md"), "Shared rules.\n");
    await symlink(join(root, "shared.md"), join(root, ".claude", "CLAUDE.md"));
    app = await startServer({ HOME: root, XDG_CONFIG_HOME: join(root, "config"), NIGHTSHIFT_PLUGIN_ROOT: pluginRoot, ...(await fakeAgentPath(join(root, "bin"), "claude", join(root, "agent-args.json"))) });
  });

  afterEach(async () => {
    await app.close();
    await removeFolder(root);
  });

  it("lists every saved memory with its project, and deletes one with the line that leads to it", async () => {
    const listed = await memories();
    expect(listed.map(({ host, name, project, index }) => [host, name, project, index]).sort()).toEqual([
      ["claude", "MEMORY", "/work/lamp", true],
      ["claude", "tea", "/work/lamp", false],
      ["claude", "tests", "/work/lamp", false],
      ["codex", "summary", null, false],
    ]);
    expect((await send("DELETE", at(join(memory, "tea.md")))).status).toBe(200);
    expect((await readdir(memory)).sort()).toEqual(["MEMORY.md", "tests.md"]);
    expect(await readFile(join(memory, "MEMORY.md"), "utf8")).toBe("# Memory\n- [Tests](tests.md) — style\n");
  });

  it("saves a change only over the text it was made from, and never a file no list named or one that is locked", async () => {
    const tea = join(memory, "tea.md");
    expect((await call(app, at(tea))).status, "nothing listed it yet").toBe(404);
    const codex = (await memories()).find(({ host }) => host === "codex");
    expect((await send("PUT", TOLD_PATHS.file, { path: tea, text: "Coffee.\n", was: TEA })).status).toBe(200);
    const late = await send("PUT", TOLD_PATHS.file, { path: tea, text: "Water.\n", was: TEA });
    expect([late.status, (await json<ErrorBody>(Promise.resolve(late))).error]).toEqual([409, ERROR_CODES.fileChanged]);
    expect(await readFile(tea, "utf8")).toBe("Coffee.\n");
    const secret = join(root, "shared.md");
    expect((await send("PUT", TOLD_PATHS.file, { path: secret, text: "", was: "Shared rules.\n" })).status).toBe(404);
    expect((await send("DELETE", at(secret))).status).toBe(404);
    expect(codex?.lock).toBe(TOLD_LOCKS.agent);
    expect((await send("DELETE", at(codex?.path ?? ""))).status).toBe(400);
    expect((await readdir(join(root, ".codex", "memories")))).toEqual(["summary.md"]);
  });

  it("works the list out from the files before a conversation's first message, and writes through a link", async () => {
    const { id } = await json<ChatSessionSummary>(call(app, CHAT_PATHS.sessions, { host: "claude", purpose: "assistant" }));
    const told = await json<ToldResponse>(call(app, TOLD_PATHS.session(id)));
    const link = join(root, ".claude", "CLAUDE.md");
    expect(told.entries.filter(({ kind }) => kind === "skill")).toMatchObject([{ name: "ideas", owner: "person", lock: null }]);
    expect(told).toMatchObject({ host: "claude", reported: false, known: true });
    expect(told.entries.find(({ path }) => path === link)).toMatchObject({ owner: "person", standing: TOLD_STANDINGS.expected, lock: null });
    const saved = await json<ToldFile>(send("PUT", TOLD_PATHS.file, { path: link, text: "New rules.\n", was: "Shared rules.\n" }));
    expect(saved.text).toBe("New rules.\n");
    expect(await readFile(join(root, "shared.md"), "utf8")).toBe("New rules.\n");
    expect((await send("DELETE", at(link))).status).toBe(200);
    expect(await readFile(join(root, "shared.md"), "utf8"), "only the link goes").toBe("New rules.\n");
  });
});
