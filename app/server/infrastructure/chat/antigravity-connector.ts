import { spawn } from "node:child_process";
import { createInterface } from "node:readline";
import type { Readable, Writable } from "node:stream";
import { Client } from "@modelcontextprotocol/sdk/client/index.js";
import { StreamableHTTPClientTransport } from "@modelcontextprotocol/sdk/client/streamableHttp.js";
import { type ChatEvent, MCP_SERVER_NAME, PERMISSION_TOOL } from "../../../contracts/chat.js";
import { QUESTION_TOOL } from "../../application/chat/chat-service.js";
import {
  type PersonAnswer,
  acpOptions,
  elicitationBody,
  elicitationQuestions,
  parseAntigravityLine,
  permissionBody,
  permissionTool,
} from "../../domain/chat/antigravity-acp.js";
import type { ChatConnector, ChatProcess, LaunchOptions, McpAccess, ProcessCallbacks } from "../../application/chat/ports.js";

/** The CLI the person installed and signed in to; never a copy of our own. */
export const ANTIGRAVITY_COMMAND = "agy";
/** How long the opening exchange may take before the agent is treated as not having started. */
const HANDSHAKE_MS = 30_000;
/** How long a stopping agent gets after its input closes before it is told to stop. */
const STOP_GRACE_MS = 3_000;
const STDERR_TAIL = 4_000;

/**
 * Arguments for one session. `agy acp` is the Agent Client Protocol server. A saved Gemini key
 * is not a flag: it rides in the environment, and the session is told to use the Gemini API.
 */
export const antigravityArguments = (env: Readonly<Record<string, string>>): string[] => {
  const key = env["GEMINI_API_KEY"];
  const settings = key === undefined || key === "" ? [] : ["--settings", JSON.stringify({ modelProvider: "gemini" })];
  return [...settings, "acp", "--stdio"];
};

/** What the connector needs from the agent's process. */
export interface AgentProcess {
  readonly stdin: Writable;
  readonly stdout: Readable;
  readonly stderr: Readable;
  on(event: "exit", listener: (code: number | null) => void): unknown;
  on(event: "error", listener: (error: Error) => void): unknown;
  kill(signal: NodeJS.Signals): boolean;
}

type Spawn = (command: string, args: string[], options: { cwd: string; env: NodeJS.ProcessEnv }) => AgentProcess;

/** Asks the person through the session's permission tool and returns their answer. */
export type Ask = (mcp: McpAccess, tool: string, input: unknown) => Promise<PersonAnswer>;

const defaultSpawn: Spawn = (command, args, options) => spawn(command, args, { cwd: options.cwd, env: options.env, stdio: ["pipe", "pipe", "pipe"] });

interface RpcMessage {
  readonly id?: string | number;
  readonly method?: string;
  readonly params?: unknown;
  readonly result?: unknown;
  readonly error?: { readonly message?: string };
}

const record = (value: unknown): Readonly<Record<string, unknown>> | undefined =>
  typeof value === "object" && value !== null && !Array.isArray(value) ? (value as Readonly<Record<string, unknown>>) : undefined;

const parseRpc = (line: string): RpcMessage | undefined => {
  let parsed: unknown;
  try {
    parsed = JSON.parse(line);
  } catch {
    return undefined;
  }
  const data = record(parsed);
  if (data === undefined) return undefined;
  const id = data["id"];
  const error = record(data["error"]);
  return {
    ...(typeof id === "string" || typeof id === "number" ? { id } : {}),
    ...(typeof data["method"] === "string" ? { method: data["method"] } : {}),
    ...(data["params"] !== undefined ? { params: data["params"] } : {}),
    ...(data["result"] !== undefined ? { result: data["result"] } : {}),
    ...(error !== undefined ? { error: { ...(typeof error["message"] === "string" ? { message: error["message"] } : {}) } } : {}),
  };
};

const personAnswer = (content: unknown): PersonAnswer => {
  const text = (Array.isArray(content) ? content : []).map(record).find((block) => block?.["type"] === "text")?.["text"];
  const parsed = record(typeof text === "string" ? (JSON.parse(text) as unknown) : undefined);
  if (parsed === undefined) throw new Error("the permission tool returned an answer the app does not understand");
  const behavior = parsed["behavior"];
  if (behavior !== "allow" && behavior !== "deny") throw new Error("the permission tool returned an answer the app does not understand");
  return {
    behavior,
    ...(typeof parsed["message"] === "string" ? { message: parsed["message"] } : {}),
    ...("updatedInput" in parsed ? { updatedInput: parsed["updatedInput"] } : {}),
  };
};

/** The session's own MCP permission tool, which is how the screen receives the question. */
const askOverMcp: Ask = async (mcp, tool, input) => {
  const client = new Client({ name: "nightshift", version: "0.1.0" });
  const transport = new StreamableHTTPClientTransport(new URL(mcp.url), { requestInit: { headers: { Authorization: `Bearer ${mcp.token}` } } });
  await client.connect(transport);
  try {
    const result = await client.callTool({ name: PERMISSION_TOOL, arguments: { tool_name: tool, input } });
    return personAnswer(result.content);
  } finally {
    await client.close();
  }
};

const sessionIdOf = (result: unknown): string => {
  const id = record(result)?.["sessionId"];
  if (typeof id !== "string" || id === "") throw new Error("Antigravity did not name the conversation");
  return id;
};

/** Antigravity over `agy acp`: one conversation, streamed, with permissions and questions asked of the person. */
export const antigravityConnector = (spawnProcess: Spawn = defaultSpawn, ask: Ask = askOverMcp): ChatConnector => ({
  host: "antigravity",
  launch(options: LaunchOptions, callbacks: ProcessCallbacks): ChatProcess {
    const child = spawnProcess(ANTIGRAVITY_COMMAND, antigravityArguments(options.env), { cwd: options.cwd, env: { ...process.env, ...options.env } });
    const redact = (detail: string): string => {
      const key = options.env["GEMINI_API_KEY"];
      return key === undefined || key === "" ? detail : detail.replaceAll(key, "[redacted]");
    };
    let stderr = "";
    let exited = false;
    let settled = false;
    let sessionId: string | null = null;
    let busy = false;
    let accumulated = "";
    let nextIdNumber = 1;
    const queue: string[] = [];
    const pending = new Map<string | number, (message: RpcMessage) => void>();
    let resolveExit: () => void = () => undefined;
    const exitPromise = new Promise<void>((resolve) => {
      resolveExit = resolve;
    });

    const finish = (code: number | null, detail: string): void => {
      if (exited) return;
      exited = true;
      callbacks.onExit(code, detail);
    };
    const rejectPending = (message: string): void => {
      for (const waiter of pending.values()) waiter({ error: { message } });
      pending.clear();
    };
    const done = (code: number | null, detail: string): void => {
      if (settled) return;
      settled = true;
      rejectPending("Antigravity stopped");
      finish(code, redact(detail));
      resolveExit();
    };

    child.stderr.setEncoding("utf8");
    child.stderr.on("data", (chunk: string) => {
      stderr = (stderr + chunk).slice(-STDERR_TAIL);
    });

    const write = (message: object): void => {
      if (exited) return;
      child.stdin.write(`${JSON.stringify(message)}\n`);
    };
    const nextId = (): number => {
      const id = nextIdNumber;
      nextIdNumber += 1;
      return id;
    };
    const request = (method: string, params: object): Promise<unknown> =>
      new Promise((resolve, reject) => {
        const id = nextId();
        const timer = setTimeout(() => {
          pending.delete(id);
          reject(new Error(`${method} timed out`));
        }, HANDSHAKE_MS);
        pending.set(id, (message) => {
          clearTimeout(timer);
          if (message.error !== undefined) reject(new Error(redact(message.error.message ?? `${method} failed`)));
          else resolve(message.result);
        });
        write({ jsonrpc: "2.0", id, method, params });
      });

    const deliver = (event: ChatEvent): void => {
      if (event.kind === "text-delta") {
        accumulated += event.text;
        callbacks.onEvent(event);
        return;
      }
      if (event.kind === "turn-end") {
        const text = accumulated;
        accumulated = "";
        if (text !== "") callbacks.onEvent({ kind: "message", role: "assistant", text });
        callbacks.onEvent({ kind: "turn-end", isError: event.isError, text: text === "" ? event.text : text });
        return;
      }
      callbacks.onEvent(event);
    };

    const pump = (): void => {
      if (busy || sessionId === null || exited) return;
      const text = queue.shift();
      if (text === undefined) return;
      busy = true;
      write({ jsonrpc: "2.0", id: nextId(), method: "session/prompt", params: { sessionId, prompt: [{ type: "text", text }] } });
    };

    const askOrDeny = async (tool: string, input: unknown): Promise<PersonAnswer> => {
      try {
        return await ask(options.mcp, tool, input);
      } catch {
        callbacks.onEvent({ kind: "error", message: "The question could not be put to the person, so it was declined." });
        return { behavior: "deny", message: "The question could not be asked." };
      }
    };
    const replyTo = async (message: RpcMessage): Promise<unknown> => {
      if (message.method === "session/request_permission") {
        const tool = permissionTool(message.params);
        return permissionBody(await askOrDeny(tool.name, tool.input), acpOptions(message.params));
      }
      if (message.method === "elicitation/create") {
        const questions = elicitationQuestions(message.params).map((question) => ({
          question: question.question,
          options: question.choices.map((choice) => ({ label: choice.label })),
        }));
        return elicitationBody(message.params, await askOrDeny(QUESTION_TOOL, { questions }));
      }
      throw new Error(`nightshift does not handle ${message.method ?? "that request"}`);
    };
    const answerClient = async (message: RpcMessage): Promise<void> => {
      if (message.id === undefined) return;
      try {
        write({ jsonrpc: "2.0", id: message.id, result: await replyTo(message) });
      } catch (error) {
        write({ jsonrpc: "2.0", id: message.id, error: { code: -32601, message: error instanceof Error ? error.message : "unsupported" } });
      }
    };

    const onLine = (line: string): void => {
      if (line.trim() === "") return;
      const message = parseRpc(line);
      if (message === undefined) {
        callbacks.onEvent({ kind: "error", message: `the agent printed a line that is not JSON: ${line.slice(0, 200)}` });
        return;
      }
      if (message.method !== undefined && message.id !== undefined) {
        void answerClient(message);
        return;
      }
      if (message.id !== undefined) {
        const waiter = pending.get(message.id);
        if (waiter !== undefined) {
          pending.delete(message.id);
          waiter(message);
        } else if (message.error !== undefined && busy) {
          callbacks.onEvent({ kind: "error", message: redact(message.error.message ?? "Antigravity refused the turn") });
          accumulated = "";
          busy = false;
          callbacks.onEvent({ kind: "turn-end", isError: true, text: "" });
          callbacks.onEvent({ kind: "state", state: "idle" });
          pump();
          return;
        }
      }
      const parsed = parseAntigravityLine(line);
      for (const event of parsed.events) deliver(event);
      if (parsed.turnEnded) {
        busy = false;
        pump();
      }
    };

    createInterface({ input: child.stdout }).on("line", onLine);
    child.on("exit", (code) => done(code, stderr.trim()));
    child.on("error", (error) => done(-1, `${ANTIGRAVITY_COMMAND} could not start: ${error.message}`));

    const sessionParams = {
      cwd: options.cwd,
      mcpServers: [
        {
          type: "http",
          name: MCP_SERVER_NAME,
          url: options.mcp.url,
          headers: [{ name: "Authorization", value: `Bearer ${options.mcp.token}` }],
        },
      ],
      _meta: { antigravity: { systemPrompt: { append: options.instructions } } },
    };
    void (async () => {
      try {
        await request("initialize", {
          protocolVersion: 1,
          clientCapabilities: { fs: { readTextFile: false, writeTextFile: false }, terminal: false, elicitation: { form: {} } },
          clientInfo: { name: "nightshift", version: "0.1.0" },
        });
        const opened =
          options.resumeHostSessionId === null
            ? await request("session/new", sessionParams)
            : await request("session/resume", { ...sessionParams, sessionId: options.resumeHostSessionId });
        sessionId = sessionIdOf(opened);
        callbacks.onHostSessionId(sessionId);
        if (options.model !== null) {
          try {
            await request("session/set_model", { sessionId, modelId: options.model });
          } catch (error) {
            callbacks.onEvent({
              kind: "error",
              message: `Antigravity kept its current model: ${error instanceof Error ? redact(error.message) : "the model was refused"}`,
            });
          }
        }
        pump();
      } catch (error) {
        done(-1, error instanceof Error ? error.message : "Antigravity did not start");
        child.kill("SIGINT");
      }
    })();

    return {
      send(text) {
        if (exited) return;
        queue.push(text);
        pump();
      },
      async stop() {
        if (exited) return;
        if (sessionId !== null) {
          if (busy) write({ jsonrpc: "2.0", method: "session/cancel", params: { sessionId } });
          write({ jsonrpc: "2.0", id: nextId(), method: "session/close", params: { sessionId } });
        }
        child.stdin.end();
        const timer = setTimeout(() => child.kill("SIGINT"), STOP_GRACE_MS);
        await exitPromise;
        clearTimeout(timer);
      },
    };
  },
});
