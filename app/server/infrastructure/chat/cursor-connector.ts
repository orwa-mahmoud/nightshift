import { spawn } from "node:child_process";
import { createInterface } from "node:readline";
import type { Readable, Writable } from "node:stream";
import { CHAT_HOSTS, SESSION_STATES } from "../../../contracts/chat.js";
import type { ChatConnector, ChatProcess, LaunchOptions, PersonAnswer, ProcessCallbacks } from "../../application/chat/ports.js";
import { chosenAnswers, questionAsk } from "../../domain/chat/person-answer.js";
import {
  ASK_QUESTION_METHOD,
  askResult,
  CURSOR_COMMAND,
  cursorArguments,
  cursorInitializeParams,
  cursorPromptParams,
  cursorSessionParams,
  eventsFromUpdate,
  isOwnCatalogTool,
  parseRpcLine,
  permissionResult,
  readAskQuestions,
  readPermissionRequest,
  type RpcMessage,
  sessionIdFrom,
  withInstructions,
} from "../../domain/chat/cursor-acp.js";

export { CURSOR_COMMAND, cursorArguments };

/** How long a stopping agent gets after its input closes before it is told to stop. */
const STOP_GRACE_MS = 3_000;
const STDERR_TAIL = 4_000;

interface AgentProcess {
  readonly stdin: Writable;
  readonly stdout: Readable;
  readonly stderr: Readable;
  on(event: "exit", listener: (code: number | null) => void): unknown;
  on(event: "error", listener: (error: Error) => void): unknown;
  kill(signal: NodeJS.Signals): boolean;
}

type Spawn = (command: string, args: readonly string[], options: { cwd: string; env: NodeJS.ProcessEnv }) => AgentProcess;

const defaultSpawn: Spawn = (command, args, options) => spawn(command, args, { cwd: options.cwd, env: options.env, stdio: ["pipe", "pipe", "pipe"] });

const messageOf = (error: unknown): string => (error instanceof Error ? error.message : String(error));

const asRecord = (value: unknown): Readonly<Record<string, unknown>> | undefined =>
  typeof value === "object" && value !== null && !Array.isArray(value) ? (value as Readonly<Record<string, unknown>>) : undefined;

interface Pending {
  resolve(result: unknown): void;
  reject(error: Error): void;
}

/**
 * One `agent acp` process. The handshake (initialize, then session/new or session/load) finishes
 * before the first prompt, and updates from a resumed session's replay are ignored: the transcript
 * already holds that conversation.
 */
class CursorSession {
  readonly #child: AgentProcess;
  readonly #options: LaunchOptions;
  readonly #callbacks: ProcessCallbacks;
  readonly #pending = new Map<number, Pending>();
  readonly #queue: string[] = [];
  readonly #exit: Promise<void>;
  #nextId = 0;
  #stderr = "";
  #sessionId: string | null = null;
  #turnText = "";
  #open = false;
  #busy = false;
  #introduced = false;
  #exited = false;

  constructor(child: AgentProcess, options: LaunchOptions, callbacks: ProcessCallbacks) {
    this.#child = child;
    this.#options = options;
    this.#callbacks = callbacks;
    child.stderr.setEncoding("utf8");
    child.stderr.on("data", (chunk: string) => {
      this.#stderr = (this.#stderr + chunk).slice(-STDERR_TAIL);
    });
    this.#exit = new Promise((resolve) => {
      const finish = (code: number | null, detail: string) => {
        if (this.#exited) return;
        this.#exited = true;
        for (const pending of this.#pending.values()) pending.reject(new Error("Cursor stopped"));
        this.#pending.clear();
        callbacks.onExit(code, detail);
        resolve();
      };
      child.on("exit", (code) => finish(code, this.#stderr.trim()));
      child.on("error", (error) => finish(-1, `${CURSOR_COMMAND} could not start: ${error.message}`));
    });
    createInterface({ input: child.stdout }).on("line", (line) => this.#onLine(line));
    void this.#handshake();
  }

  enqueue(text: string): void {
    this.#queue.push(text);
    void this.#pump();
  }

  async stop(): Promise<void> {
    if (this.#exited) return;
    if (this.#sessionId !== null && this.#busy) {
      this.#write({ jsonrpc: "2.0", method: "session/cancel", params: { sessionId: this.#sessionId } });
    }
    this.#child.stdin.end();
    const timer = setTimeout(() => this.#child.kill("SIGINT"), STOP_GRACE_MS);
    await this.#exit;
    clearTimeout(timer);
  }

  async #handshake(): Promise<void> {
    try {
      await this.#request("initialize", cursorInitializeParams());
      const created = await this.#request(
        this.#options.resumeHostSessionId === null ? "session/new" : "session/load",
        cursorSessionParams(this.#options),
      );
      const sessionId = this.#options.resumeHostSessionId ?? sessionIdFrom(created);
      if (sessionId === undefined) throw new Error("Cursor did not return a session id");
      this.#sessionId = sessionId;
      this.#callbacks.onHostSessionId(sessionId);
      if (this.#options.model !== null) {
        try {
          await this.#request("session/set_model", { sessionId, modelId: this.#options.model });
        } catch (error) {
          this.#callbacks.onEvent({ kind: "error", message: `Cursor could not use the model ${this.#options.model}: ${messageOf(error)}` });
        }
      }
      this.#open = true;
      void this.#pump();
    } catch (error) {
      if (this.#exited) return;
      this.#callbacks.onEvent({ kind: "error", message: `Cursor could not start: ${messageOf(error)}` });
      this.#callbacks.onEvent({ kind: "state", state: SESSION_STATES.ended });
    }
  }

  async #pump(): Promise<void> {
    if (this.#busy || !this.#open || this.#exited) return;
    const text = this.#queue.shift();
    const sessionId = this.#sessionId;
    if (text === undefined || sessionId === null) return;
    this.#busy = true;
    this.#turnText = "";
    const spoken = this.#introduced || this.#options.resumeHostSessionId !== null ? text : withInstructions(text, this.#options.instructions);
    this.#introduced = true;
    this.#callbacks.onEvent({ kind: "state", state: SESSION_STATES.working });
    try {
      const result = await this.#request("session/prompt", cursorPromptParams(sessionId, spoken));
      if (this.#exited) return;
      const stop = asRecord(result)?.["stopReason"];
      const reason = typeof stop === "string" ? stop : "end_turn";
      if (this.#turnText !== "") this.#callbacks.onEvent({ kind: "message", role: "assistant", text: this.#turnText });
      this.#callbacks.onEvent({
        kind: "turn-end",
        isError: reason !== "end_turn" && reason !== "cancelled",
        text: this.#turnText,
      });
      this.#callbacks.onEvent({ kind: "state", state: SESSION_STATES.idle });
    } catch (error) {
      if (!this.#exited) {
        this.#callbacks.onEvent({ kind: "error", message: messageOf(error) });
        this.#callbacks.onEvent({ kind: "turn-end", isError: true, text: this.#turnText });
        this.#callbacks.onEvent({ kind: "state", state: SESSION_STATES.idle });
      }
    } finally {
      this.#busy = false;
      void this.#pump();
    }
  }

  #request(method: string, params: unknown): Promise<unknown> {
    const id = ++this.#nextId;
    return new Promise((resolve, reject) => {
      this.#pending.set(id, { resolve, reject });
      this.#write({ jsonrpc: "2.0", id, method, params });
    });
  }

  #write(payload: unknown): void {
    if (this.#exited || this.#child.stdin.destroyed) return;
    this.#child.stdin.write(`${JSON.stringify(payload)}\n`);
  }

  #onLine(line: string): void {
    const parsed = parseRpcLine(line);
    if (parsed.kind === "empty") return;
    if (parsed.kind === "unreadable") {
      this.#callbacks.onEvent({ kind: "error", message: `the agent printed a line that is not JSON: ${parsed.line}` });
      return;
    }
    const message = parsed.message;
    if (message.method !== undefined && message.id !== undefined) {
      void this.#onRequest(message);
      return;
    }
    if (message.id !== undefined) {
      this.#settle(message);
      return;
    }
    if (!this.#open || message.method !== "session/update") return;
    for (const event of eventsFromUpdate(message.params)) {
      if (event.kind === "text-delta") this.#turnText += event.text;
      this.#callbacks.onEvent(event);
    }
  }

  #settle(message: RpcMessage): void {
    const id = message.id;
    const key = typeof id === "number" ? id : typeof id === "string" && /^[0-9]+$/.test(id) ? Number(id) : undefined;
    if (key === undefined) return;
    const pending = this.#pending.get(key);
    if (pending === undefined) return;
    this.#pending.delete(key);
    if (message.errorMessage !== undefined) pending.reject(new Error(message.errorMessage));
    else pending.resolve(message.result);
  }

  async #onRequest(message: RpcMessage): Promise<void> {
    const id = message.id;
    if (id === undefined) return;
    try {
      if (message.method === "session/request_permission") {
        const request = readPermissionRequest(message.params);
        if (request === undefined) {
          this.#write({ jsonrpc: "2.0", id, result: { outcome: { outcome: "cancelled" } } });
          return;
        }
        const answer = isOwnCatalogTool(request) ? ({ behavior: "allow" } as const) : await this.#ask(request.tool, request.input);
        this.#write({ jsonrpc: "2.0", id, result: permissionResult(request.options, answer.behavior) });
        return;
      }
      if (message.method === ASK_QUESTION_METHOD) {
        const asked = readAskQuestions(message.params);
        if (asked === undefined) {
          this.#write({ jsonrpc: "2.0", id, result: { outcome: { outcome: "cancelled" } } });
          return;
        }
        const ask = questionAsk(asked.questions.map((question) => ({ question: question.prompt, options: question.options.map((option) => option.label) })));
        const answer = await this.#ask(ask.tool, ask.input);
        this.#write({ jsonrpc: "2.0", id, result: askResult(asked.questions, answer.behavior, chosenAnswers(answer)) });
        return;
      }
      this.#write({ jsonrpc: "2.0", id, error: { code: -32601, message: `${message.method ?? "request"} is not available` } });
    } catch (error) {
      this.#write({ jsonrpc: "2.0", id, result: { outcome: { outcome: "cancelled" } } });
      this.#callbacks.onEvent({ kind: "error", message: messageOf(error) });
    }
  }

  async #ask(tool: string, input: unknown): Promise<PersonAnswer> {
    if (this.#callbacks.askPerson === undefined) return { behavior: "deny", message: "The app cannot ask the person." };
    return this.#callbacks.askPerson(tool, input);
  }
}

/** Cursor over `agent acp`. The person's own CLI, with their sign-in or the key the app saved for it. */
export const cursorConnector = (spawnProcess: Spawn = defaultSpawn): ChatConnector => ({
  host: CHAT_HOSTS.cursor,
  launch(options, callbacks): ChatProcess {
    const child = spawnProcess(CURSOR_COMMAND, cursorArguments(), { cwd: options.cwd, env: { ...process.env, ...options.env } });
    const session = new CursorSession(child, options, callbacks);
    return { send: (text) => session.enqueue(text), stop: () => session.stop() };
  },
});
