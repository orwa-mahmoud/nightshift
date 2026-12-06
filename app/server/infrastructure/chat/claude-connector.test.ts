import { EventEmitter } from "node:events";
import { readFileSync } from "node:fs";
import { PassThrough } from "node:stream";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";
import type { ChatEvent } from "../../../contracts/chat.js";
import { PERSON_WAIT_MS } from "../../../contracts/chat.js";
import { claudeArguments, claudeConnector } from "./claude-connector.js";

const RECORDING = fileURLToPath(new URL("../../../fixtures/chat/claude-hello.jsonl", import.meta.url));

/** A stand-in for the claude process that prints a recorded conversation. */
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

const options = {
  sessionId: "s1",
  cwd: "/work/project",
  model: "sonnet",
  resumeHostSessionId: "host-123",
  mcp: { url: "http://127.0.0.1:4848/api/mcp/sessions/s1", token: "secret" },
  instructions: "Be helpful.",
  env: { ANTHROPIC_API_KEY: "saved-key" },
};

describe("the Claude Code connector", () => {
  it("replays a recorded conversation into the session's events", async () => {
    const events: ChatEvent[] = [];
    const hostIds: string[] = [];
    let sentInput = "";
    let startedWith: NodeJS.ProcessEnv = {};
    await new Promise<void>((resolve) => {
      const process = claudeConnector((...[, , spawnOptions]) => {
        startedWith = spawnOptions.env;
        const child = recordedProcess(readFileSync(RECORDING, "utf8"));
        child.stdin.on("data", (chunk: Buffer) => {
          sentInput += chunk.toString();
        });
        return child;
      }).launch(options, {
        onEvent: (event) => events.push(event),
        onHostSessionId: (id) => hostIds.push(id),
        onExit: () => resolve(),
      });
      process.send("Reply with exactly: hello from the recording");
    });
    expect(JSON.parse(sentInput)).toEqual({ type: "user", message: { role: "user", content: "Reply with exactly: hello from the recording" } });
    expect(startedWith["ANTHROPIC_API_KEY"]).toBe("saved-key");
    expect(hostIds[0]).toMatch(/^[0-9a-f-]{36}$/);
    expect(events).toEqual([
      { kind: "state", state: "working" },
      { kind: "text-delta", text: "hello from the recording" },
      { kind: "message", role: "assistant", text: "hello from the recording" },
      { kind: "turn-end", isError: false, text: "hello from the recording" },
      { kind: "state", state: "idle" },
    ]);
  });

  it("asks permissions through the session's own tool, resumes the host's session, and names the model", () => {
    const args = claudeArguments(options);
    expect(args).toEqual(expect.arrayContaining(["--input-format", "stream-json", "--output-format", "stream-json"]));
    expect(args[args.indexOf("--permission-prompt-tool") + 1]).toBe("mcp__nightshift__permission");
    expect(args[args.indexOf("--allowedTools") + 1]).toBe("mcp__nightshift__*");
    expect(args[args.indexOf("--resume") + 1]).toBe("host-123");
    expect(args[args.indexOf("--model") + 1]).toBe("sonnet");
    const config = JSON.parse(args[args.indexOf("--mcp-config") + 1] ?? "{}") as { mcpServers: Record<string, { headers: Record<string, string>; timeout: number }> };
    expect(config.mcpServers["nightshift"]?.headers["Authorization"]).toBe("Bearer secret");
    expect(config.mcpServers["nightshift"]?.timeout).toBe(PERSON_WAIT_MS);
  });
});
