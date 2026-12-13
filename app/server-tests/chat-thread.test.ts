import { cp, mkdir, mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { AUTH, ERROR_CODES } from "../contracts/api.js";
import type { ChatEvent, ChatSessionSummary, MessageAccepted, MessageQueue, QueueResponse, SessionDetail } from "../contracts/chat.js";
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

  it("keeps messages written during a turn in line, sends one a turn in order, and refuses a change made from an older view", async () => {
    // One turn that waits, then a plain answer to whatever comes next.
    const plain = [{ type: "system", subtype: "init", session_id: "host-1" }, assistant({ type: "text", text: "Done." }), END];
    await writeFile(join(root, "script.json"), JSON.stringify([[{ type: "system", subtype: "init", session_id: "host-1" }, { fake: "wait", file: gate }, assistant({ type: "text", text: "First done." }), END], plain, plain, plain]));
    const session = (await (await post(CHAT_PATHS.sessions, { host: "claude", purpose: "assistant" })).json()) as ChatSessionSummary;
    expect((await (await post(CHAT_PATHS.messages(session.id), { text: "one" })).json()) as MessageAccepted).toEqual({ accepted: true, queued: false });
    await until(async () => ((await detailOf(session.id)).session.state === "working" ? true : undefined));
    for (const text of ["two", "three", "four"]) {
      expect((await (await post(CHAT_PATHS.messages(session.id), { text })).json()) as MessageAccepted).toEqual({ accepted: true, queued: true });
    }
    const line = (await detailOf(session.id)).queue;
    expect(line.messages.map((message) => [message.text, message.state])).toEqual([["two", "waiting"], ["three", "waiting"], ["four", "waiting"]]);
    // Nothing of the line is in the conversation yet.
    expect((await detailOf(session.id)).events.filter((kept) => kept.event.kind === "message")).toHaveLength(1);

    // One window edits; another, still on the older view, tries to remove: it is refused and shown the line as it stands.
    const third = line.messages[1]?.id ?? "";
    const edited = (await (await post(CHAT_PATHS.queue(session.id), { op: "edit", id: third, text: "three, edited", revision: line.revision })).json()) as QueueResponse;
    expect(edited.queue.revision).toBeGreaterThan(line.revision);
    const stale = await post(CHAT_PATHS.queue(session.id), { op: "remove", id: third, revision: line.revision });
    expect(stale.status).toBe(409);
    const refused = (await stale.json()) as { error: string; queue: MessageQueue };
    expect(refused.error).toBe(ERROR_CODES.lineChanged);
    expect(refused.queue.messages.map((message) => message.text)).toEqual(["two", "three, edited", "four"]);
    expect((await post(CHAT_PATHS.queue(session.id), { op: "shuffle", revision: edited.queue.revision })).status).toBe(400);

    // The first turn ends, and each waiting message goes as a turn of its own, in order.
    await writeFile(gate, "");
    const done = await until(async () => {
      const detail = await detailOf(session.id);
      return detail.events.filter((kept) => kept.event.kind === "turn-end").length === 4 && detail.session.state === "idle" ? detail : undefined;
    });
    expect(done.queue.messages).toEqual([]);
    const said = done.events.filter((kept) => kept.event.kind === "message" && kept.event.role === "user").map((kept) => [kept.turn, (kept.event as Extract<ChatEvent, { kind: "message" }>).text]);
    expect(said).toEqual([[1, "one"], [2, "two"], [3, "three, edited"], [4, "four"]]);
    // What the agent itself was handed: each once, in that order.
    const received = (await readFile(join(root, "script.json.received"), "utf8")).trim().split("\n").map((handed) => (JSON.parse(handed) as { message: { content: string } }).message.content);
    expect(received).toEqual(["one", "two", "three, edited", "four"]);
  });

  it("keeps what the agent reports about the room a turn took, and compacts on request with the agent's own message", async () => {
    // The turn's result as Claude Code writes it: the last request holds the window's contents, and the model names its window.
    const reported = {
      ...END,
      usage: { input_tokens: 30, cache_read_input_tokens: 49_000, cache_creation_input_tokens: 500, output_tokens: 900, iterations: [{ input_tokens: 10, cache_read_input_tokens: 49_000, cache_creation_input_tokens: 490, output_tokens: 500 }] },
      modelUsage: { "claude-4-sonnet": { inputTokens: 30, outputTokens: 900, cacheReadInputTokens: 49_000, cacheCreationInputTokens: 500, contextWindow: 200_000 } },
    };
    const init = { type: "system", subtype: "init", session_id: "host-1" };
    await writeFile(join(root, "script.json"), JSON.stringify([[init, assistant({ type: "text", text: "Done." }), reported], [init, { type: "system", subtype: "compact_boundary" }, END]]));
    const session = (await (await post(CHAT_PATHS.sessions, { host: "claude", purpose: "assistant" })).json()) as ChatSessionSummary;
    await post(CHAT_PATHS.messages(session.id), { text: "one" });
    const first = await settled(session.id, 1);
    expect(kinds(first)).toEqual(["message", "message", "context", "turn-end"]);
    expect(first.events.find((kept) => kept.event.kind === "context")?.event).toEqual({
      kind: "context",
      settled: true,
      used: 50_000,
      window: 200_000,
      model: "claude-4-sonnet",
      parts: { cache: 49_000, "last-turn": 900, "session-total": 50_430 },
    });
    // The report reaches an open page as it happens, numbered like every other event.
    expect(seen.some((event) => event.event.kind === "context")).toBe(true);

    expect((await post(CHAT_PATHS.compact(session.id), {})).status).toBe(204);
    const second = await settled(session.id, 2);
    expect(kinds(second).slice(4)).toEqual(["message", "compaction", "turn-end"]);
    const received = (await readFile(join(root, "script.json.received"), "utf8")).trim().split("\n").map((handed) => (JSON.parse(handed) as { message: { content: string } }).message.content);
    expect(received).toEqual(["one", "/compact"]);
    expect((await post(CHAT_PATHS.compact("no-such-session"), {})).status).toBe(404);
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
