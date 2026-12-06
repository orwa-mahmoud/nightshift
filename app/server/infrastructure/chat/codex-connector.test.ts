import { EventEmitter } from "node:events";
import { readFileSync } from "node:fs";
import { PassThrough } from "node:stream";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";
import type { ChatEvent } from "../../../contracts/chat.js";
import type { LaunchOptions, PersonAnswer } from "../../application/chat/ports.js";
import { CODEX_MCP_TOKEN_ENV } from "../../domain/chat/codex-protocol.js";
import { codexConnector } from "./codex-connector.js";

const RECORDING = fileURLToPath(new URL("../../../fixtures/chat/codex-hello.jsonl", import.meta.url));
const THREAD = "00000000-0000-7000-8000-000000000014";

/** A stand-in for the codex process that prints a recorded conversation. */
const recordedProcess = (lines: string) => {
  const child = Object.assign(new EventEmitter(), {
    stdin: new PassThrough(),
    stdout: new PassThrough(),
    stderr: new PassThrough(),
    kill: (): boolean => true,
  });
  setTimeout(() => {
    child.stdout.end(lines);
    child.stdout.on("end", () => setTimeout(() => child.emit("exit", 0), 10));
  }, 5);
  return child;
};

const options: LaunchOptions = {
  sessionId: "s1",
  cwd: "/work/project",
  model: "gpt-test",
  resumeHostSessionId: null,
  mcp: { url: "http://127.0.0.1:4848/api/mcp/sessions/s1", token: "secret-token" },
  instructions: "Be helpful.",
  env: { CODEX_API_KEY: "saved-key" },
};

const messagesOf = (stdin: string): { method?: string; id?: number; params?: Record<string, unknown>; result?: unknown; error?: unknown }[] =>
  stdin
    .split("\n")
    .filter((line) => line !== "")
    .map((line) => JSON.parse(line) as { method?: string; id?: number; params?: Record<string, unknown> });

const drive = async (
  lines: string,
  launch: LaunchOptions,
  text: string,
  askPerson?: (tool: string, input: unknown) => Promise<PersonAnswer>,
) => {
  const events: ChatEvent[] = [];
  const hostIds: string[] = [];
  let stdin = "";
  let env: NodeJS.ProcessEnv = {};
  let args: readonly string[] = [];
  await new Promise<void>((resolve) => {
    const process = codexConnector((command, commandArgs, spawnOptions) => {
      expect(command).toBe("codex");
      args = commandArgs;
      env = spawnOptions.env;
      const child = recordedProcess(lines);
      child.stdin.on("data", (chunk: Buffer) => {
        stdin += chunk.toString();
      });
      return child;
    }).launch(launch, {
      onEvent: (event) => events.push(event),
      onHostSessionId: (id) => hostIds.push(id),
      onExit: () => { resolve(); },
      ...(askPerson === undefined ? {} : { askPerson }),
    });
    process.send(text);
  });
  return { events, hostIds, stdin, env, args, messages: messagesOf(stdin) };
};

describe("the Codex connector", () => {
  it("replays a recorded conversation into the session's events", async () => {
    const { events, hostIds, env, args, messages } = await drive(readFileSync(RECORDING, "utf8"), options, "Reply with exactly: hello from the recording");
    expect(args).toEqual(["app-server"]);
    expect(env.CODEX_API_KEY).toBe("saved-key");
    expect(env[CODEX_MCP_TOKEN_ENV]).toBe("secret-token");
    expect(messages.map((message) => message.method)).toEqual(["initialize", "initialized", "thread/start", "turn/start"]);
    expect(messages[2]?.params).toMatchObject({
      cwd: "/work/project",
      model: "gpt-test",
      approvalPolicy: "untrusted",
      developerInstructions: "Be helpful.",
      config: { mcp_servers: { nightshift: { url: options.mcp.url, bearer_token_env_var: CODEX_MCP_TOKEN_ENV } } },
    });
    expect(messages[3]?.params).toMatchObject({ threadId: THREAD, input: [{ type: "text", text: "Reply with exactly: hello from the recording" }] });
    expect(JSON.stringify(messages)).not.toContain("secret-token");
    expect(hostIds).toContain(THREAD);
    expect(events).toEqual([
      { kind: "state", state: "working" },
      { kind: "text-delta", text: "hello from the recording" },
      { kind: "message", role: "assistant", text: "hello from the recording" },
      { kind: "turn-end", isError: false, text: "" },
      { kind: "state", state: "idle" },
    ]);
  });

  it("resumes the host's thread when the session already has one", async () => {
    const handshake = `${JSON.stringify({ id: 1, result: { userAgent: "nightshift/0.172.0" } })}\n${JSON.stringify({ id: 2, result: { thread: { id: "thread-9" } } })}\n`;
    const { messages } = await drive(handshake, { ...options, model: null, resumeHostSessionId: "thread-9" }, "continue");
    expect(messages[2]).toMatchObject({ method: "thread/resume", params: { threadId: "thread-9", excludeTurns: true } });
    expect(messages[2]?.params).not.toHaveProperty("model");
    expect(messages[3]).toMatchObject({ method: "turn/start", params: { threadId: "thread-9", input: [{ type: "text", text: "continue" }] } });
  });

  it("sends the person's answer back to a command approval", async () => {
    const approval = {
      id: 4,
      method: "item/commandExecution/requestApproval",
      params: { itemId: "i", threadId: THREAD, turnId: "u", startedAtMs: 1, command: "printf ping > ping.txt", cwd: "/work/project" },
    };
    const lines = `${[
      JSON.stringify({ id: 1, result: { userAgent: "nightshift/0.172.0" } }),
      JSON.stringify({ id: 2, result: { thread: { id: THREAD } } }),
      JSON.stringify(approval),
    ].join("\n")}\n`;
    let asked: { tool: string; input: unknown } | undefined;
    const { messages } = await drive(lines, options, "write ping", (tool, input) => {
      asked = { tool, input };
      return Promise.resolve({ behavior: "allow" });
    });
    expect(asked).toEqual({ tool: "command", input: { command: "printf ping > ping.txt", cwd: "/work/project" } });
    expect(messages).toContainEqual({ id: 4, result: { decision: "accept" } });
  });
});
