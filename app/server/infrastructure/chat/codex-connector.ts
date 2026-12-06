import { spawn } from "node:child_process";
import type { Readable, Writable } from "node:stream";
import { createInterface } from "node:readline";
import { CHAT_HOSTS } from "../../../contracts/chat.js";
import type { ChatConnector, ChatProcess, LaunchOptions, PersonAnswer, ProcessCallbacks } from "../../application/chat/ports.js";
import type { CodexAnswer, CodexAsk, CodexResponse } from "../../domain/chat/codex-protocol.js";
import {
  CODEX_COMMAND,
  CODEX_MCP_TOKEN_ENV,
  CODEX_STOP_GRACE_MS,
  codexArguments,
  codexInitializeRequest,
  codexInitializedNotification,
  codexThreadRequest,
  codexTurnRequest,
  parseCodexLine,
} from "../../domain/chat/codex-protocol.js";

const STDERR_TAIL = 4_000;

/** What the connector needs from the agent's process. */
export interface AgentProcess {
  readonly stdin: Writable;
  readonly stdout: Readable;
  readonly stderr: Readable;
  on(event: "exit", listener: (code: number | null) => void): unknown;
  on(event: "error", listener: (error: Error) => void): unknown;
  kill(signal: NodeJS.Signals): boolean;
}

type Spawn = (command: string, args: readonly string[], options: { cwd: string; env: NodeJS.ProcessEnv }) => AgentProcess;

const defaultSpawn: Spawn = (command, args, options) => spawn(command, args, { cwd: options.cwd, env: options.env, stdio: ["pipe", "pipe", "pipe"] });

const record = (value: unknown): Readonly<Record<string, unknown>> | undefined =>
  typeof value === "object" && value !== null && !Array.isArray(value) ? (value as Readonly<Record<string, unknown>>) : undefined;

const toCodexAnswer = (answer: PersonAnswer): CodexAnswer => {
  if (answer.behavior === "deny") return { behavior: "deny", message: answer.message };
  const answers = record(record(answer.updatedInput)?.["answers"]);
  if (answers === undefined) return { behavior: "allow" };
  const chosen: Record<string, string> = {};
  for (const [key, value] of Object.entries(answers)) {
    if (typeof value === "string") chosen[key] = value;
  }
  return { behavior: "allow", answers: chosen };
};

/**
 * Codex over its experimental app-server: one process per session, speaking newline JSON on stdio.
 * A conversation already open in Codex's own app is a different process, so this does not take it over.
 */
export const codexConnector = (spawnProcess: Spawn = defaultSpawn): ChatConnector => ({
  host: CHAT_HOSTS.codex,
  launch(options: LaunchOptions, callbacks: ProcessCallbacks): ChatProcess {
    const child = spawnProcess(CODEX_COMMAND, codexArguments(), {
      cwd: options.cwd,
      env: { ...process.env, ...options.env, [CODEX_MCP_TOKEN_ENV]: options.mcp.token },
    });
    let stderr = "";
    let exited = false;
    let nextId = 1;
    let threadId: string | null = null;
    let ready = false;
    let turnOpen = false;
    const queue: string[] = [];
    const pending = new Map<number, "initialize" | "thread" | "turn">();

    const write = (message: unknown): void => {
      if (exited || child.stdin.destroyed) return;
      child.stdin.write(`${JSON.stringify(message)}\n`);
    };
    const flush = (): void => {
      if (!ready || threadId === null || turnOpen) return;
      const text = queue.shift();
      if (text === undefined) return;
      turnOpen = true;
      const id = nextId++;
      pending.set(id, "turn");
      write(codexTurnRequest(id, threadId, text));
    };
    const onResponse = (response: CodexResponse): void => {
      const id = typeof response.id === "number" ? response.id : Number(response.id);
      if (!Number.isInteger(id)) return;
      const kind = pending.get(id);
      if (kind === undefined) return;
      pending.delete(id);
      if (!response.ok) {
        callbacks.onEvent({ kind: "error", message: response.error ?? "Codex rejected the request" });
        if (kind === "turn") {
          turnOpen = false;
          flush();
        }
        return;
      }
      if (kind === "initialize") {
        write(codexInitializedNotification());
        const id = nextId++;
        pending.set(id, "thread");
        write(
          codexThreadRequest(id, {
            cwd: options.cwd,
            model: options.model,
            resumeThreadId: options.resumeHostSessionId,
            mcpUrl: options.mcp.url,
            instructions: options.instructions,
          }),
        );
        return;
      }
      if (kind === "thread") {
        if (response.threadId === undefined) {
          callbacks.onEvent({ kind: "error", message: "Codex started a conversation without an id" });
          return;
        }
        threadId = response.threadId;
        ready = true;
        callbacks.onHostSessionId(response.threadId);
        flush();
      }
    };
    const answerAsk = (ask: CodexAsk): void => {
      const askPerson = callbacks.askPerson;
      if (askPerson === undefined) {
        write({ id: ask.id, ...ask.resultFor({ behavior: "deny", message: "The app cannot ask the person." }) });
        return;
      }
      void askPerson(ask.tool, ask.input)
        .then((answer) => {
          const reply = ask.resultFor(toCodexAnswer(answer));
          write({ id: ask.id, ...reply });
        })
        .catch((error: unknown) => {
          write({ id: ask.id, error: { code: -32000, message: error instanceof Error ? error.message : "the question failed" } });
        });
    };

    child.stderr.setEncoding("utf8");
    child.stderr.on("data", (chunk: string) => {
      stderr = (stderr + chunk).slice(-STDERR_TAIL);
    });
    child.stdin.on("error", () => {
      // Closing the pipe can raise this; the exit handler already reports the stop.
    });
    createInterface({ input: child.stdout }).on("line", (line) => {
      const parsed = parseCodexLine(line);
      if (parsed.hostSessionId !== undefined) callbacks.onHostSessionId(parsed.hostSessionId);
      for (const event of parsed.events) {
        callbacks.onEvent(event);
        if (event.kind === "turn-end") {
          turnOpen = false;
          flush();
        }
      }
      if (parsed.response !== undefined) onResponse(parsed.response);
      if (parsed.ask !== undefined) answerAsk(parsed.ask);
      if (parsed.unsupportedRequestId !== undefined) {
        write({ id: parsed.unsupportedRequestId, error: { code: -32601, message: "nightshift does not handle this Codex request" } });
        callbacks.onEvent({ kind: "error", message: "Codex asked for something this app does not handle yet" });
      }
    });
    const exit = new Promise<void>((resolve) => {
      child.on("exit", (code) => {
        exited = true;
        callbacks.onExit(code, stderr.trim());
        resolve();
      });
    });
    child.on("error", (error) => {
      exited = true;
      callbacks.onExit(-1, `${CODEX_COMMAND} could not start: ${error.message}`);
    });
    const initializeId = nextId++;
    pending.set(initializeId, "initialize");
    write(codexInitializeRequest(initializeId));

    return {
      send(text) {
        queue.push(text);
        flush();
      },
      async stop() {
        if (exited) return;
        child.stdin.end();
        const timer = setTimeout(() => child.kill("SIGINT"), CODEX_STOP_GRACE_MS);
        await exit;
        clearTimeout(timer);
      },
    };
  },
});
