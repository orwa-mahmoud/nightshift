import { EventEmitter } from "node:events";
import { readFileSync } from "node:fs";
import { PassThrough } from "node:stream";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";
import type { ChatEvent } from "../../../contracts/chat.js";
import { QUESTION_TOOL } from "../../../contracts/chat.js";
import type { LaunchOptions } from "../../application/chat/ports.js";
import type { ProcessCallbacks } from "../../application/chat/ports.js";
import { antigravityArguments, antigravityConnector } from "./antigravity-connector.js";

type Ask = NonNullable<ProcessCallbacks["askPerson"]>;

const fixture = (name: string): string => readFileSync(fileURLToPath(new URL(`../../../fixtures/chat/${name}`, import.meta.url)), "utf8");

const HOST_SESSION = "11111111-1111-4111-8111-111111111111";

const options = (overrides: Partial<LaunchOptions> = {}): LaunchOptions => ({
  sessionId: "s1",
  cwd: "/work/project",
  model: "gemini-4-hydrogen-low",
  resumeHostSessionId: null,
  mcp: { url: "http://127.0.0.1:4848/api/mcp/sessions/s1", token: "secret" },
  instructions: "Be helpful.",
  env: {},
  ...overrides,
});

interface Sent {
  readonly id?: string | number;
  readonly method?: string;
  readonly params?: Readonly<Record<string, unknown>>;
  readonly result?: unknown;
}

/** A stand-in for `agy acp` that answers the handshake and then plays a recorded turn. */
const recordedProcess = (recording: string, sent: Sent[]) => {
  const child = Object.assign(new EventEmitter(), {
    stdin: new PassThrough(),
    stdout: new PassThrough(),
    stderr: new PassThrough(),
    kill: (): boolean => true,
  });
  const lines = recording.split("\n").filter((line) => line.trim() !== "");
  const waiting = new Set(
    lines.flatMap((line) => {
      const message = JSON.parse(line) as { id?: string | number; method?: string };
      return message.method !== undefined && message.id !== undefined ? [message.id] : [];
    }),
  );
  let buffer = "";
  let promptId: string | number | undefined;
  let finished = false;
  const writeOut = (line: string): void => {
    child.stdout.write(`${line}\n`);
  };
  const finish = (id: string | number): void => {
    if (finished) return;
    finished = true;
    writeOut(JSON.stringify({ jsonrpc: "2.0", id, result: { stopReason: "end_turn" } }));
    setTimeout(() => child.emit("exit", 0), 10);
  };
  child.stdin.on("data", (chunk: Buffer) => {
    buffer += chunk.toString();
    const parts = buffer.split("\n");
    buffer = parts.pop() ?? "";
    for (const part of parts) {
      if (part.trim() === "") continue;
      const message = JSON.parse(part) as Sent;
      sent.push(message);
      if (message.method === "initialize" || message.method === "session/set_model" || message.method === "session/close") {
        writeOut(JSON.stringify({ jsonrpc: "2.0", id: message.id, result: {} }));
      } else if (message.method === "session/new") {
        writeOut(JSON.stringify({ jsonrpc: "2.0", id: message.id, result: { sessionId: HOST_SESSION } }));
      } else if (message.method === "session/resume") {
        const resumed = typeof message.params?.sessionId === "string" ? message.params.sessionId : HOST_SESSION;
        writeOut(JSON.stringify({ jsonrpc: "2.0", id: message.id, result: { sessionId: resumed } }));
      } else if (message.method === "session/prompt") {
        promptId = message.id;
        for (const line of lines) writeOut(line);
        if (waiting.size === 0 && promptId !== undefined) finish(promptId);
      } else if (message.method === undefined && message.id !== undefined && waiting.has(message.id)) {
        waiting.delete(message.id);
        if (waiting.size === 0 && promptId !== undefined) finish(promptId);
      }
    }
  });
  child.stdin.on("end", () => child.emit("exit", 0));
  return child;
};

const allow: Ask = () => Promise.resolve({ behavior: "allow" });

const run = async (recording: string, launchOptions: LaunchOptions, ask: Ask = allow) => {
  const sent: Sent[] = [];
  const events: ChatEvent[] = [];
  const hostIds: string[] = [];
  let startedWith: NodeJS.ProcessEnv = {};
  let commandArgs: readonly string[] = [];
  await new Promise<void>((resolve) => {
    const process = antigravityConnector((...[, args, spawnOptions]) => {
      commandArgs = args;
      startedWith = spawnOptions.env;
      return recordedProcess(recording, sent);
    }).launch(launchOptions, {
      askPerson: ask,
      onEvent: (event) => {
        events.push(event);
        if (event.kind === "state" && event.state === "idle") resolve();
      },
      onHostSessionId: (id) => hostIds.push(id),
      onExit: () => { resolve(); },
    });
    process.send("Reply with exactly: hello from the recording");
  });
  return { sent, events, hostIds, startedWith, commandArgs };
};

describe("the Antigravity connector", () => {
  it("replays a recorded conversation into the session's events", async () => {
    const { sent, events, hostIds, commandArgs } = await run(fixture("antigravity-hello.jsonl"), options());
    expect(commandArgs).toEqual(["acp", "--stdio"]);
    expect(sent.map((message) => message.method)).toEqual(["initialize", "session/new", "session/set_model", "session/prompt"]);
    const created = sent[1]?.params;
    const servers = created?.mcpServers as { headers: { name: string; value: string }[] }[];
    expect(servers[0]?.headers).toEqual([{ name: "Authorization", value: "Bearer secret" }]);
    expect(created?._meta).toEqual({ antigravity: { systemPrompt: { append: "Be helpful." } } });
    expect(sent[2]?.params).toEqual({ sessionId: HOST_SESSION, modelId: "gemini-4-hydrogen-low" });
    const prompt = sent[3]?.params?.prompt as { type: string; text: string }[];
    expect(prompt).toEqual([{ type: "text", text: "Reply with exactly: hello from the recording" }]);
    expect(hostIds).toEqual([HOST_SESSION]);
    expect(events).toEqual([
      { kind: "text-delta", text: "hello" },
      { kind: "text-delta", text: " from the recording" },
      { kind: "message", role: "assistant", text: "hello from the recording" },
      { kind: "turn-end", isError: false, text: "hello from the recording" },
      { kind: "state", state: "idle" },
    ]);
  });

  it("asks the person before a recorded tool runs, and sends their allow", async () => {
    const asked: { tool: string; input: unknown }[] = [];
    const ask: Ask = (tool, input) => {
      asked.push({ tool, input });
      return Promise.resolve({ behavior: "allow" });
    };
    const { sent, events } = await run(fixture("antigravity-permission.jsonl"), options({ model: null }), ask);
    expect(asked).toEqual([{ tool: "write_file", input: { Content: "ping", Overwrite: true, Path: "/work/project/note.txt" } }]);
    expect(events).toContainEqual({ kind: "tool-call", id: "call_10897916576859000449", name: "write_file", input: { Content: "ping", Overwrite: true, Path: "/work/project/note.txt" } });
    expect(sent.find((message) => message.id === "1" && message.method === undefined)?.result).toEqual({ outcome: { outcome: "selected", optionId: "allow" } });
  });

  it("asks a recorded question and returns the form's own value", async () => {
    const asked: string[] = [];
    const ask: Ask = (tool) => {
      asked.push(tool);
      return Promise.resolve({ behavior: "allow", updatedInput: { answers: { "Which color do you prefer?": "Red" } } });
    };
    const { sent } = await run(fixture("antigravity-question.jsonl"), options({ model: null }), ask);
    expect(asked).toEqual([QUESTION_TOOL]);
    expect(sent.find((message) => message.id === "1" && message.method === undefined)?.result).toEqual({ action: "accept", content: { q1: "1" } });
  });

  it("resumes the host's conversation", async () => {
    const { sent, hostIds } = await run(fixture("antigravity-hello.jsonl"), options({ resumeHostSessionId: "host-123", model: null }));
    expect(sent.map((message) => message.method)).toEqual(["initialize", "session/resume", "session/prompt"]);
    expect(sent[1]?.params?.sessionId).toBe("host-123");
    expect(hostIds).toEqual(["host-123"]);
  });

  it("passes a saved key only in the process environment, with the session pointed at the Gemini API", async () => {
    const { startedWith, commandArgs } = await run(fixture("antigravity-hello.jsonl"), options({ env: { GEMINI_API_KEY: "saved-key" }, model: null }));
    expect(startedWith.GEMINI_API_KEY).toBe("saved-key");
    expect(commandArgs).toEqual(["--settings", JSON.stringify({ modelProvider: "gemini" }), "acp", "--stdio"]);
    expect(antigravityArguments({})).toEqual(["acp", "--stdio"]);
  });
});
