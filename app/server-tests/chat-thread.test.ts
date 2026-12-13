import { cp, mkdir, mkdtemp, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { AUTH } from "../contracts/api.js";
import type { ChatEvent, ChatSessionSummary, SessionDetail } from "../contracts/chat.js";
import { CHAT_PATHS } from "../contracts/chat.js";
import type { AppEvent } from "../contracts/events.js";
import { SETTINGS_PATHS, type SettingsResponse } from "../contracts/settings.js";
import { fakeAgentPath, projectIdOf, type RunningServer, startServer } from "./support/server.js";

const harbor = fileURLToPath(new URL("../fixtures/harbor", import.meta.url));

const assistant = (...content: unknown[]) => ({ type: "assistant", message: { content } });
const result = (id: string, text: string, isError = false) => ({ type: "user", message: { content: [{ type: "tool_result", tool_use_id: id, is_error: isError, content: text }] } });
const tool = (id: string, name: string, input: unknown) => ({ type: "tool_use", id, name, input });
const delta = (text: string) => ({ type: "stream_event", event: { type: "content_block_delta", delta: { type: "text_delta", text } } });
const END = { type: "result", subtype: "success", is_error: false, result: "" };

/** The turns the stand-in agent plays: a full one that waits in the middle of a command, one cut short, and a plain one. */
const turns = (gate: string) => [
  [
    { type: "system", subtype: "init", session_id: "host-1" },
    assistant({ type: "thinking", thinking: "The heading lives in the exporter." }, { type: "text", text: "I will fix the heading." }, tool("t1", "Edit", { file_path: "src/export.ts", old_string: "Titel", new_string: "Title" })),
    result("t1", "edited"),
    assistant(tool("t2", "Bash", { command: "npm test" })),
    { fake: "wait", file: gate },
    result("t2", "1 failed", true),
    assistant(tool("t3", "Grep", { pattern: "Titel" })),
    result("t3", "src/export.ts:4:Titel\nsrc/import.ts:9:Titel"),
    { type: "system", subtype: "compact_boundary" },
    { type: "user", isCompactSummary: true, message: { content: [{ type: "text", text: "So far: the heading is fixed in one file." }] } },
    delta("Both files "),
    delta("are fixed."),
    assistant({ type: "text", text: "Both files are fixed." }),
    END,
  ],
  [{ type: "system", subtype: "init", session_id: "host-1" }, delta("Half an "), delta("answ"), { fake: "exit", code: 3 }],
  [{ type: "system", subtype: "init", session_id: "host-1" }, assistant({ type: "text", text: "Here again." }), END],
];

describe("a conversation's events", () => {
  let root: string;
  let app: RunningServer;
  let gate: string;
  let seen: Extract<AppEvent, { type: "chat" }>[];
  let stop: () => void;
  const headers = () => ({ [AUTH.headerName]: app.key, "content-type": "application/json" });
  const post = (path: string, body: unknown, method = "POST") => fetch(`${app.url}${path}`, { method, headers: headers(), body: JSON.stringify(body) });
  const detailOf = async (id: string) => (await (await fetch(`${app.url}${CHAT_PATHS.session(id)}`, { headers: headers() })).json()) as SessionDetail;
  const until = async <T>(read: () => Promise<T | undefined> | T | undefined): Promise<T> => {
    const deadline = Date.now() + 8_000;
    while (Date.now() < deadline) {
      const found = await read();
      if (found !== undefined) return found;
      await new Promise((resolve) => setTimeout(resolve, 20));
    }
    throw new Error("what was waited for never came");
  };
  const kinds = (detail: SessionDetail): string[] => detail.events.map((kept) => kept.event.kind);
  const settled = (id: string, turn: number) => until(async () => {
    const detail = await detailOf(id);
    return detail.events.some((kept) => kept.turn === turn && (kept.event.kind === "turn-end" || kept.event.kind === "interrupted")) && detail.session.state !== "working" ? detail : undefined;
  });

  beforeEach(async () => {
    root = await mkdtemp(join(tmpdir(), "nightshift-thread-"));
    gate = join(root, "go");
    const script = join(root, "script.json");
    await writeFile(script, JSON.stringify(turns(gate)));
    const project = join(root, "harbor");
    await cp(harbor, project, { recursive: true });
    const config = join(root, "config");
    await mkdir(join(config, "nightshift"), { recursive: true });
    await writeFile(join(config, "nightshift", "projects.md"), `${project}\n`);
    const env = { HOME: root, XDG_CONFIG_HOME: config, NIGHTSHIFT_FAKE_AGENT_SCRIPT: script, ...(await fakeAgentPath(join(root, "bin"), "claude", join(root, "args.json"))) };
    app = await startServer(env);
    seen = [];
    const response = await fetch(`${app.url}/api/events`, { headers: { [AUTH.headerName]: app.key } });
    const reader: ReadableStreamDefaultReader<Uint8Array> | undefined = response.body?.getReader();
    if (reader === undefined) throw new Error("the live stream has no body");
    stop = () => void reader.cancel();
    void (async () => {
      const decoder = new TextDecoder();
      let buffer = "";
      for (;;) {
        const { value, done } = await reader.read();
        if (done) return;
        buffer += decoder.decode(value, { stream: true });
        const blocks = buffer.split("\n\n");
        buffer = blocks.pop() ?? "";
        for (const block of blocks) {
          const data = block.split("\n").find((line) => line.startsWith("data: "));
          const event = data === undefined ? undefined : (JSON.parse(data.slice(6)) as AppEvent);
          if (event?.type === "chat") seen.push(event);
        }
      }
    })();
  });

  afterEach(async () => {
    stop();
    await app.close();
    await rm(root, { recursive: true, force: true });
  });

  it("keeps every event in order, replays what a page missed once, and marks a turn cut short and a switch", async () => {
    const session = (await (await post(CHAT_PATHS.sessions, { host: "claude", purpose: "assistant" })).json()) as ChatSessionSummary;
    expect(session.runId).toBeNull();
    expect((await post(CHAT_PATHS.messages(session.id), { text: "Fix the heading." })).status).toBe(202);

    // The page goes away while the command runs: what it last heard is the call, not its result.
    const during = await until(async () => {
      const detail = await detailOf(session.id);
      return detail.events.some((kept) => kept.event.kind === "tool-call" && kept.event.name === "Bash") ? detail : undefined;
    });
    expect(kinds(during)).toEqual(["message", "thinking", "message", "tool-call", "tool-result", "tool-call"]);
    await writeFile(gate, "");
    const whole = await settled(session.id, 1);

    // Everything, in the order it happened, each once.
    expect(kinds(whole)).toEqual(["message", "thinking", "message", "tool-call", "tool-result", "tool-call", "tool-result", "tool-call", "tool-result", "compaction", "compaction", "message", "turn-end"]);
    const numbers = whole.events.map((kept) => kept.seq);
    expect(numbers).toEqual([...numbers].sort((a, b) => a - b));
    expect(new Set(numbers).size).toBe(numbers.length);
    // What came after the page left is exactly what it has not seen: nothing twice, nothing skipped.
    const missed = whole.events.filter((kept) => kept.seq > during.lastSeq);
    expect(missed.map((kept) => kept.event.kind)).toEqual(["tool-result", "tool-call", "tool-result", "compaction", "compaction", "message", "turn-end"]);
    expect(missed[0]?.event).toMatchObject({ kind: "tool-result", id: "t2", isError: true, text: "1 failed" });
    expect(whole.events.find((kept) => kept.event.kind === "thinking")?.event).toEqual({ kind: "thinking", text: "The heading lives in the exporter." });
    expect(whole.events.filter((kept) => kept.event.kind === "compaction").map((kept) => (kept.event as Extract<ChatEvent, { kind: "compaction" }>).summary)).toEqual(["", "So far: the heading is fixed in one file."]);
    expect(whole.partial).toBe("");
    expect(whole.events.every((kept) => kept.turn === 1)).toBe(true);

    // The live stream numbered every event, pieces of the reply too, with no number twice and none missing.
    const live = seen.filter((event) => event.sessionId === session.id && event.seq !== null).map((event) => event.seq);
    expect(live).toEqual(live.map((_, index) => index + 1));
    expect(live.at(-1)).toBe(whole.lastSeq);
    expect(seen.filter((event) => event.event.kind === "text-delta")).toHaveLength(2);

    // The same thread after the app's answer is asked for again.
    expect((await detailOf(session.id)).events).toEqual(whole.events);

    // The agent exits in the middle of the next turn: the reply so far is kept, and the thread says where it broke off.
    expect((await post(CHAT_PATHS.messages(session.id), { text: "And the rest?" })).status).toBe(202);
    const cut = await settled(session.id, 2);
    const second = cut.events.filter((kept) => kept.turn === 2).map((kept) => kept.event);
    expect(second.map((event) => event.kind)).toEqual(["message", "error", "interrupted"]);
    expect(second[2]).toEqual({ kind: "interrupted", text: "Half an answ" });
    expect(cut.session.state).toBe("ended");

    // A change of model is a line of its own.
    const changed = await post(CHAT_PATHS.session(session.id), { model: "opus" }, "PATCH");
    expect(changed.status).toBe(200);
    const after = await detailOf(session.id);
    expect(after.events.at(-1)?.event).toEqual({ kind: "switch", what: "model", from: "", to: "opus" });

    // The next turn is its own: it ends once, under its own number.
    expect((await post(CHAT_PATHS.messages(session.id), { text: "Again." })).status).toBe(202);
    const third = await settled(session.id, 3);
    expect(third.events.filter((kept) => kept.turn === 3).map((kept) => kept.event.kind)).toEqual(["message", "message", "turn-end"]);
    expect(third.events.filter((kept) => kept.event.kind === "turn-end")).toHaveLength(2);
  });

  it("binds a run session to one run, and remembers how much of each tool call to show", async () => {
    const projectId = projectIdOf(join(root, "harbor"));
    const named = await post(CHAT_PATHS.sessions, { host: "claude", purpose: "run", projectId, runId: "tidy-logs" });
    expect(named.status).toBe(200);
    expect(((await named.json()) as ChatSessionSummary).runId).toBe("tidy-logs");
    expect((await post(CHAT_PATHS.sessions, { host: "claude", purpose: "run", projectId, runId: "no-such-run" })).status).toBe(400);
    const plan = (await (await post(CHAT_PATHS.sessions, { host: "claude", purpose: "plan", projectId })).json()) as ChatSessionSummary;
    expect(plan.runId).toBeNull();

    const before = (await (await fetch(`${app.url}${SETTINGS_PATHS.settings}`, { headers: headers() })).json()) as SettingsResponse;
    expect(before.settings.toolDensity).toBe("list");
    const set = await post(SETTINGS_PATHS.settings, { toolDensity: "open" }, "PUT");
    expect(((await set.json()) as SettingsResponse).settings.toolDensity).toBe("open");
    expect((await post(SETTINGS_PATHS.settings, { toolDensity: "everything" }, "PUT")).status).toBe(400);
  });
});
