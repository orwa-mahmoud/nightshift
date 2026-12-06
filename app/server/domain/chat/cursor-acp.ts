import type { ChatEvent } from "../../../contracts/chat.js";
import { MCP_SERVER_NAME } from "../../../contracts/chat.js";
import { CATALOG_TOOLS } from "../../../contracts/catalog.js";

interface McpEndpoint {
  readonly url: string;
  readonly token: string;
}

/**
 * Cursor's `agent acp` speaks the Agent Client Protocol, version 1, as newline-delimited JSON-RPC.
 * The CLI's `--help` names no further flags; the model, the resume id and the MCP server travel
 * in `session/new`, `session/load` and `session/set_model`.
 */
export const CURSOR_PROTOCOL_VERSION = 1;
export const CURSOR_COMMAND = "agent";
export const ASK_QUESTION_METHOD = "cursor/ask_question";

export const cursorArguments = (): readonly string[] => ["acp"];

const asRecord = (value: unknown): Readonly<Record<string, unknown>> | undefined =>
  typeof value === "object" && value !== null && !Array.isArray(value) ? (value as Readonly<Record<string, unknown>>) : undefined;

export interface RpcMessage {
  readonly id?: number | string;
  readonly method?: string;
  readonly params?: unknown;
  readonly result?: unknown;
  readonly errorMessage?: string;
}

export type ParsedLine = { readonly kind: "empty" } | { readonly kind: "unreadable"; readonly line: string } | { readonly kind: "message"; readonly message: RpcMessage };

/** One stdout line from `agent acp`. A line that is not JSON is kept, never dropped. */
export const parseRpcLine = (line: string): ParsedLine => {
  if (line.trim() === "") return { kind: "empty" };
  let parsed: unknown;
  try {
    parsed = JSON.parse(line);
  } catch {
    return { kind: "unreadable", line: line.slice(0, 200) };
  }
  const data = asRecord(parsed);
  if (data === undefined) return { kind: "unreadable", line: line.slice(0, 200) };
  const error = asRecord(data.error);
  const id = data.id;
  return {
    kind: "message",
    message: {
      ...(typeof id === "number" || typeof id === "string" ? { id } : {}),
      ...(typeof data.method === "string" ? { method: data.method } : {}),
      ...("params" in data ? { params: data.params } : {}),
      ...("result" in data ? { result: data.result } : {}),
      ...(error === undefined ? {} : { errorMessage: typeof error.message === "string" ? error.message : "Cursor rejected the request" }),
    },
  };
};

export const cursorInitializeParams = (): {
  protocolVersion: number;
  clientCapabilities: { fs: { readTextFile: false; writeTextFile: false }; terminal: false };
  clientInfo: { name: string; version: string };
} => ({
  protocolVersion: CURSOR_PROTOCOL_VERSION,
  clientCapabilities: { fs: { readTextFile: false, writeTextFile: false }, terminal: false },
  clientInfo: { name: "nightshift", version: "0.1.0" },
});

/** The session's own MCP server, in the shape `agent acp` accepts for an HTTP server. */
export const cursorMcpServer = (
  mcp: McpEndpoint,
): { name: string; type: "http"; url: string; headers: readonly { name: string; value: string }[] } => ({
  name: MCP_SERVER_NAME,
  type: "http",
  url: mcp.url,
  headers: [{ name: "Authorization", value: `Bearer ${mcp.token}` }],
});

export const cursorSessionParams = (options: {
  readonly cwd: string;
  readonly mcp: McpEndpoint;
  readonly resumeHostSessionId: string | null;
}): { cwd: string; mcpServers: readonly ReturnType<typeof cursorMcpServer>[]; sessionId?: string } => ({
  cwd: options.cwd,
  mcpServers: [cursorMcpServer(options.mcp)],
  ...(options.resumeHostSessionId === null ? {} : { sessionId: options.resumeHostSessionId }),
});

/** ACP has no system-prompt field. A new session hears its purpose as the lead of the first prompt. */
export const withInstructions = (text: string, instructions: string): string => (instructions === "" ? text : `${instructions}\n\n${text}`);

export const cursorPromptParams = (sessionId: string, text: string): { sessionId: string; prompt: readonly [{ type: "text"; text: string }] } => ({
  sessionId,
  prompt: [{ type: "text", text }],
});

export const sessionIdFrom = (result: unknown): string | undefined => {
  const id = asRecord(result)?.sessionId;
  return typeof id === "string" && id !== "" ? id : undefined;
};

const textBlock = (content: unknown): string => {
  const block = asRecord(content);
  return block?.type === "text" && typeof block.text === "string" ? block.text : "";
};

const toolText = (content: unknown): string => {
  if (!Array.isArray(content)) return "";
  return content
    .map((item) => {
      const block = asRecord(item);
      return block?.type === "content" ? textBlock(block.content) : "";
    })
    .join("");
};

/** A tool's name as Cursor gives it: its title, else its kind, else just "tool". */
const toolNameOf = (call: Readonly<Record<string, unknown>>): string => {
  if (typeof call.title === "string" && call.title !== "") return call.title;
  if (typeof call.kind === "string" && call.kind !== "") return call.kind;
  return "tool";
};

const toolCallIdOf = (update: Readonly<Record<string, unknown>>): string => (typeof update.toolCallId === "string" ? update.toolCallId : "");

const toolCallEvents = (update: Readonly<Record<string, unknown>>): ChatEvent[] => {
  const id = toolCallIdOf(update);
  return id === "" ? [] : [{ kind: "tool-call", id, name: toolNameOf(update), input: update.rawInput ?? {} }];
};

/** A tool's result shows once it has finished, well or not. */
const toolResultEvents = (update: Readonly<Record<string, unknown>>): ChatEvent[] => {
  const id = toolCallIdOf(update);
  const status = update.status;
  if (id === "" || (status !== "completed" && status !== "failed")) return [];
  return [{ kind: "tool-result", id, isError: status === "failed", text: toolText(update.content) }];
};

/** What one `session/update` means for the screen. Thoughts, plans and command lists are not shown. */
export const eventsFromUpdate = (params: unknown): readonly ChatEvent[] => {
  const update = asRecord(asRecord(params)?.update);
  if (update === undefined) return [];
  switch (update.sessionUpdate) {
    case "agent_message_chunk": {
      const text = textBlock(update.content);
      return text === "" ? [] : [{ kind: "text-delta", text }];
    }
    case "tool_call":
      return toolCallEvents(update);
    case "tool_call_update":
      return toolResultEvents(update);
    default:
      return [];
  }
};

export interface PermissionOption {
  readonly optionId: string;
  readonly kind: string;
}

export interface PermissionRequest {
  readonly tool: string;
  readonly input: unknown;
  readonly options: readonly PermissionOption[];
}

const readOptions = (value: unknown): readonly PermissionOption[] => {
  if (!Array.isArray(value)) return [];
  return value.flatMap((option) => {
    const item = asRecord(option);
    if (typeof item?.optionId !== "string" || typeof item.kind !== "string") return [];
    return [{ optionId: item.optionId, kind: item.kind }];
  });
};

/**
 * True when Cursor asks to use one of the app's own catalog tools. Cursor titles such a request
 * `<server>-<tool>: <tool>`. The catalog holds every write for the person's approval itself, so the
 * app does not ask twice.
 */
export const isOwnCatalogTool = (request: PermissionRequest): boolean =>
  Object.values(CATALOG_TOOLS).some((name) => request.tool === `${MCP_SERVER_NAME}-${name}: ${name}`);

export const readPermissionRequest = (params: unknown): PermissionRequest | undefined => {
  const toolCall = asRecord(asRecord(params)?.toolCall);
  if (toolCall === undefined) return undefined;
  const tool = toolNameOf(toolCall);
  return { tool, input: toolCall.rawInput ?? { title: tool }, options: readOptions(asRecord(params)?.options) };
};

/**
 * The app's answer is allow or deny. Allow is this once, never a standing allow, because the
 * screen has no separate "always" choice.
 */
export const permissionResult = (
  options: readonly PermissionOption[],
  decision: "allow" | "deny",
): { outcome: { outcome: "selected"; optionId: string } | { outcome: "cancelled" } } => {
  const kind = decision === "allow" ? "allow_once" : "reject_once";
  const fallback = decision === "allow" ? "allow_always" : "reject_always";
  const chosen = options.find((option) => option.kind === kind) ?? options.find((option) => option.kind === fallback);
  return chosen === undefined ? { outcome: { outcome: "cancelled" } } : { outcome: { outcome: "selected", optionId: chosen.optionId } };
};

export interface CursorQuestion {
  readonly id: string;
  readonly prompt: string;
  readonly options: readonly { readonly id: string; readonly label: string }[];
}

export const readAskQuestions = (params: unknown): { readonly title: string; readonly questions: readonly CursorQuestion[] } | undefined => {
  const root = asRecord(params);
  if (!Array.isArray(root?.questions)) return undefined;
  const questions = root.questions.flatMap((question): CursorQuestion[] => {
    const item = asRecord(question);
    if (typeof item?.id !== "string" || typeof item.prompt !== "string" || !Array.isArray(item.options)) return [];
    const options = item.options.flatMap((option) => {
      const choice = asRecord(option);
      if (typeof choice?.id !== "string" || typeof choice.label !== "string") return [];
      return [{ id: choice.id, label: choice.label }];
    });
    if (options.length === 0) return [];
    return [{ id: item.id, prompt: item.prompt, options }];
  });
  const first = questions[0];
  if (first === undefined) return undefined;
  const title = root.title;
  return { title: typeof title === "string" && title !== "" ? title : first.prompt, questions };
};

export const askResult = (
  questions: readonly CursorQuestion[],
  decision: "allow" | "deny",
  answers: Readonly<Record<string, string>> | undefined,
): { outcome: { outcome: "answered"; answers: readonly { questionId: string; selectedOptionIds: readonly string[] }[] } | { outcome: "cancelled" } } => {
  if (decision === "deny") return { outcome: { outcome: "cancelled" } };
  const chosen = questions.flatMap((question) => {
    const label = answers?.[question.prompt];
    const option = question.options.find((candidate) => candidate.label === label);
    return option === undefined ? [] : [{ questionId: question.id, selectedOptionIds: [option.id] }];
  });
  return chosen.length === 0 ? { outcome: { outcome: "cancelled" } } : { outcome: { outcome: "answered", answers: chosen } };
};
