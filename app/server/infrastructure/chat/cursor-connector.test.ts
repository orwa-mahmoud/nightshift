import { EventEmitter } from "node:events";
import { readFileSync } from "node:fs";
import { PassThrough } from "node:stream";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";
import type { ChatEvent } from "../../../contracts/chat.js";
import type { LaunchOptions, ProcessCallbacks } from "../../application/chat/ports.js";

interface Ask {
  readonly tool: string;
  readonly input: unknown;
}
import { CURSOR_COMMAND, cursorArguments, cursorConnector } from "./cursor-connector.js";

const RECORDING = fileURLToPath(new URL("../../../fixtures/chat/cursor-pear.jsonl", import.meta.url));

interface Scripted {
  stdin: PassThrough;
  stdout: PassThrough;
  stderr: PassThrough;
  kill: () => boolean;
  on(event: "exit", listener: (code: number | null) => void): unknown;
  on(event: "error", listener: (error: Error) => void): unknown;
}

/** A stand-in for `agent acp` that answers the handshake and then plays a recorded turn. */
const recordedAgent = (lines: string) => {
  const child: Scripted & EventEmitter = Object.assign(new EventEmitter(), {
    stdin: new PassThrough(),
    stdout: new PassThrough(),
    stderr: new PassThrough(),
    kill: (): boolean => {
      child.emit("exit", 0);
      return true;
    },
  });
  const recording = lines.split("\n").filter((line) => line.trim() !== "");
  let buffer = "";
  let promptId: number | string | undefined;
  let cursor = 0;
  const say = (payload: unknown) => child.stdout.write(`${JSON.stringify(payload)}\n`);
  const play = () => {
    while (cursor < recording.length) {
      const line = recording[cursor];
      if (line === undefined) return;
      cursor += 1;
      child.stdout.write(`${line}\n`);
      const message = JSON.parse(line) as { id?: number | string; method?: string };
      if (message.method !== undefined && message.id !== undefined) return;
    }
    if (promptId !== undefined) {
      const id = promptId;
      promptId = undefined;
      say({ jsonrpc: "2.0", id, result: { stopReason: "end_turn" } });
    }
  };
  child.stdin.on("data", (chunk: Buffer) => {
    buffer += chunk.toString();
    const incoming = buffer.split("\n");
    buffer = incoming.pop() ?? "";
    for (const line of incoming) {
      if (line.trim() === "") continue;
      const message = JSON.parse(line) as { id?: number | string; method?: string; result?: unknown };
      if (message.method === "initialize" || message.method === "session/set_model") say({ jsonrpc: "2.0", id: message.id, result: {} });
      else if (message.method === "session/new") say({ jsonrpc: "2.0", id: message.id, result: { sessionId: "sess-pear" } });
      else if (message.method === "session/load") say({ jsonrpc: "2.0", id: message.id, result: {} });
      else if (message.method === "session/prompt") {
        promptId = message.id;
        play();
      } else if (message.method === undefined) play();
    }
  });
  return child;
};

const options = {
  sessionId: "s1",
  cwd: "/work/project",
  model: "composer-2.5",
  resumeHostSessionId: null,
  mcp: { url: "http://127.0.0.1:4848/api/mcp/sessions/s1", token: "secret" },
  instructions: "Act only on this project.",
  env: { CURSOR_API_KEY: "saved-key" },
} satisfies LaunchOptions;

const run = async (launchOptions: LaunchOptions, decide: (ask: Ask) => "allow" | "deny") => {
  const events: ChatEvent[] = [];
  const hostIds: string[] = [];
  const asks: Ask[] = [];
  let sent = "";
  let startedWith: NodeJS.ProcessEnv = {};
  let command: string[] = [];
  await new Promise<void>((resolve, reject) => {
    const timer = setTimeout(() => { reject(new Error("the recorded turn never finished")); }, 5_000);
    const process = cursorConnector((spawned, args, spawnOptions) => {
      command = [spawned, ...args];
      startedWith = spawnOptions.env;
      const child = recordedAgent(readFileSync(RECORDING, "utf8"));
      child.stdin.on("data", (chunk: Buffer) => {
        sent += chunk.toString();
      });
      return child;
    }).launch(launchOptions, {
      onEvent: (event) => {
        events.push(event);
        if (event.kind === "state" && event.state === "idle") {
          clearTimeout(timer);
          resolve();
        }
        if (event.kind === "state" && event.state === "ended") {
          clearTimeout(timer);
          resolve();
        }
      },
      onHostSessionId: (id) => hostIds.push(id),
      onExit: () => undefined,
      askPerson: (tool, input) => {
        asks.push({ tool, input });
        return Promise.resolve(decide({ tool, input }) === "allow" ? { behavior: "allow" } : { behavior: "deny", message: "Not this time." });
      },
    } satisfies ProcessCallbacks);
    process.send("Search for the term.");
  });
  return { events, hostIds, asks, sent, startedWith, command };
};

describe("the Cursor connector", () => {
  it("replays a recorded conversation, asks the person, and allows only this once", async () => {
    const { events, hostIds, asks, sent, startedWith, command } = await run(options, () => "allow");
    expect(command).toEqual([CURSOR_COMMAND, ...cursorArguments()]);
    expect(startedWith.CURSOR_API_KEY).toBe("saved-key");
    expect(hostIds).toEqual(["sess-pear"]);
    const launched = sent
      .split("\n")
      .filter((line) => line.trim() !== "")
      .map((line) => JSON.parse(line) as { method?: string; params?: Record<string, unknown> })
      .filter((message) => message.method !== undefined);
    expect(launched.map((message) => message.method)).toEqual(["initialize", "session/new", "session/set_model", "session/prompt"]);
    expect(launched[1]?.params).toMatchObject({
      cwd: "/work/project",
      mcpServers: [{ name: "nightshift", type: "http", url: options.mcp.url, headers: [{ name: "Authorization", value: "Bearer secret" }] }],
    });
    expect(launched[2]?.params).toMatchObject({ sessionId: "sess-pear", modelId: "composer-2.5" });
    expect(launched[3]?.params).toMatchObject({
      prompt: [{ type: "text", text: "Act only on this project.\n\nSearch for the term." }],
    });
    expect(asks).toEqual([{ tool: "Web search: nightshift-cursor-pear-probe", input: { title: "Web search: nightshift-cursor-pear-probe" } }]);
    const reply = sent.split("\n").map((line) => line.trim()).filter((line) => line.includes("allow-once"));
    expect(reply).toHaveLength(1);
    expect(JSON.parse(reply[0] ?? "{}")).toMatchObject({ result: { outcome: { outcome: "selected", optionId: "allow-once" } } });
    expect(events).toEqual([
      { kind: "state", state: "working" },
      { kind: "text-delta", text: "I'll search for that exact term now." },
      { kind: "tool-call", id: "call-1", name: "Web Search", input: {} },
      { kind: "tool-result", id: "call-1", isError: false, text: "" },
      { kind: "text-delta", text: "pear" },
      { kind: "message", role: "assistant", text: "I'll search for that exact term now.pear" },
      { kind: "turn-end", isError: false, text: "I'll search for that exact term now.pear" },
      { kind: "state", state: "idle" },
    ]);
  });

  it("resumes the host session and does not repeat the purpose", async () => {
    const { sent, hostIds } = await run({ ...options, resumeHostSessionId: "sess-pear", model: null }, () => "allow");
    const launched = sent
      .split("\n")
      .filter((line) => line.trim() !== "")
      .map((line) => JSON.parse(line) as { method?: string; params?: { sessionId?: string; prompt?: { text: string }[] } })
      .filter((message) => message.method !== undefined);
    expect(launched.map((message) => message.method)).toEqual(["initialize", "session/load", "session/prompt"]);
    expect(launched[1]?.params).toMatchObject({ sessionId: "sess-pear", cwd: "/work/project" });
    expect(hostIds).toEqual(["sess-pear"]);
    expect(launched[2]?.params?.prompt?.[0]?.text).toBe("Search for the term.");
  });

  it("refuses a permission when the person denies it", async () => {
    const { sent } = await run(options, () => "deny");
    const reply = sent.split("\n").map((line) => line.trim()).filter((line) => line.includes("reject-once"));
    expect(JSON.parse(reply[0] ?? "{}")).toMatchObject({ result: { outcome: { outcome: "selected", optionId: "reject-once" } } });
  });
});
