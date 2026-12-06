import type { ChatEvent } from "../../../contracts/chat.js";
import { MCP_SERVER_NAME, QUESTION_TOOL, SESSION_STATES } from "../../../contracts/chat.js";

/** The CLI the person installed and signed in to; never a copy of our own. */
export const CODEX_COMMAND = "codex";
/**
 * Codex reads the session token from the environment. The name travels in the protocol;
 * the token does not.
 */
export const CODEX_MCP_TOKEN_ENV = "NIGHTSHIFT_MCP_TOKEN";
/** How long a stopping agent gets after its input closes before it is told to stop. */
export const CODEX_STOP_GRACE_MS = 3_000;

const CLIENT_NAME = "nightshift";
const CLIENT_VERSION = "0.1.0";
/** Every command asks the person, and the person (not a reviewer model) answers. */
const APPROVAL_POLICY = "untrusted";
const SANDBOX = "workspace-write";
const REVIEWER = "user";
const TEXT_LIMIT = 2_000;

/** What the app tells Codex when a conversation starts. `model` is omitted when the person did not pick one. */
export interface CodexThreadInput {
  readonly cwd: string;
  readonly model: string | null;
  readonly resumeThreadId: string | null;
  readonly mcpUrl: string;
  readonly instructions: string;
}

/** The person's answer, in the shape the chat session already uses. */
export interface CodexAnswer {
  readonly behavior: "allow" | "deny";
  readonly message?: string;
  readonly answers?: Readonly<Record<string, string>>;
}

export type CodexRpcReply = { readonly result: unknown } | { readonly error: { readonly code: number; readonly message: string } };

/** A server request the person has to answer before Codex will continue. */
export interface CodexAsk {
  readonly id: number | string;
  readonly tool: string;
  readonly input: unknown;
  /**
   * Codex asks before each call to an MCP tool. A call to the app's own catalog is answered by the
   * app: the catalog holds every write for the person's approval itself, so the person is not asked twice.
   */
  readonly ownCatalogCall?: boolean;
  resultFor(answer: CodexAnswer): CodexRpcReply;
}

export interface CodexResponse {
  readonly id: number | string;
  readonly ok: boolean;
  readonly threadId?: string;
  readonly error?: string;
}

/** What one line of Codex's app-server output means. */
export interface CodexLine {
  readonly events: readonly ChatEvent[];
  readonly hostSessionId?: string;
  readonly response?: CodexResponse;
  readonly ask?: CodexAsk;
  /** A request this app does not understand; the connector answers it so Codex does not wait. */
  readonly unsupportedRequestId?: number | string;
}

type Json = Readonly<Record<string, unknown>>;

const record = (value: unknown): Json | undefined =>
  typeof value === "object" && value !== null && !Array.isArray(value) ? (value as Json) : undefined;

const clip = (text: string): string => (text.length > TEXT_LIMIT ? `${text.slice(0, TEXT_LIMIT)}...` : text);

/** JSON.stringify as it behaves: undefined for undefined, a function or a symbol, whatever its declared type says. */
const stringify = (value: unknown): string | undefined => JSON.stringify(value);

const describe = (value: unknown): string => {
  if (typeof value === "string") return value;
  const message = record(value)?.message;
  if (typeof message === "string") return message;
  try {
    return stringify(value) ?? "";
  } catch {
    return "";
  }
};

const commandText = (value: unknown): string => {
  if (typeof value === "string") return value;
  if (Array.isArray(value) && value.every((part) => typeof part === "string")) return value.join(" ");
  return "";
};

const statusOf = (value: unknown): string => {
  if (typeof value === "string") return value;
  const kind = record(value)?.type;
  return typeof kind === "string" ? kind : "";
};

const idOf = (data: Json): number | string | undefined => {
  const id = data.id;
  return typeof id === "number" || typeof id === "string" ? id : undefined;
};

const paramsOf = (data: Json): Json => record(data.params) ?? {};

const withOptional = (fields: {
  readonly events?: readonly ChatEvent[];
  readonly hostSessionId?: string;
  readonly response?: CodexResponse;
  readonly ask?: CodexAsk;
  readonly unsupportedRequestId?: number | string;
}): CodexLine => ({
  events: fields.events ?? [],
  ...(fields.hostSessionId === undefined ? {} : { hostSessionId: fields.hostSessionId }),
  ...(fields.response === undefined ? {} : { response: fields.response }),
  ...(fields.ask === undefined ? {} : { ask: fields.ask }),
  ...(fields.unsupportedRequestId === undefined ? {} : { unsupportedRequestId: fields.unsupportedRequestId }),
});

/** `codex app-server` over stdio. The CLI marks that command experimental. */
export const codexArguments = (): readonly string[] => ["app-server"];

export const codexInitializeRequest = (id: number): unknown => ({
  id,
  method: "initialize",
  params: {
    clientInfo: { name: CLIENT_NAME, version: CLIENT_VERSION },
    // Questions (`item/tool/requestUserInput`) are an experimental method.
    capabilities: { experimentalApi: true },
  },
});

export const codexInitializedNotification = (): unknown => ({ method: "initialized" });

/** Start a new thread, or resume the one this session already has. The MCP block is Codex config, so its keys stay snake case. */
export const codexThreadRequest = (id: number, input: CodexThreadInput): { readonly id: number; readonly method: string; readonly params: Json } => {
  const params: Record<string, unknown> = {
    cwd: input.cwd,
    approvalPolicy: APPROVAL_POLICY,
    sandbox: SANDBOX,
    approvalsReviewer: REVIEWER,
    developerInstructions: input.instructions,
    config: {
      mcp_servers: {
        [MCP_SERVER_NAME]: { url: input.mcpUrl, bearer_token_env_var: CODEX_MCP_TOKEN_ENV },
      },
    },
    ...(input.model === null ? {} : { model: input.model }),
  };
  if (input.resumeThreadId === null) return { id, method: "thread/start", params };
  return { id, method: "thread/resume", params: { ...params, threadId: input.resumeThreadId, excludeTurns: true } };
};

export const codexTurnRequest = (id: number, threadId: string, text: string): unknown => ({
  id,
  method: "turn/start",
  params: { threadId, input: [{ type: "text", text }] },
});

const decisionNames = (value: unknown): string[] => {
  if (!Array.isArray(value)) return [];
  return value.flatMap((item) => {
    if (typeof item === "string") return [item];
    const entry = record(item);
    return entry === undefined ? [] : Object.keys(entry);
  });
};

const allowDecision = (names: readonly string[]): string => {
  if (names.length === 0 || names.includes("accept")) return "accept";
  return names.includes("acceptForSession") ? "acceptForSession" : "accept";
};

const denyDecision = (names: readonly string[]): string => {
  if (names.length === 0 || names.includes("decline")) return "decline";
  return names.includes("cancel") ? "cancel" : "decline";
};

const stringField = (params: Json, key: string): string | undefined => {
  const value = params[key];
  return typeof value === "string" ? value : undefined;
};

const commandInput = (params: Json): { readonly command: string; readonly cwd?: string; readonly reason?: string } => {
  const cwd = stringField(params, "cwd");
  const reason = stringField(params, "reason");
  return {
    command: commandText(params.command),
    ...(cwd === undefined ? {} : { cwd }),
    ...(reason === undefined ? {} : { reason }),
  };
};

/** The older approval request's answer: approved, or denied with the person's reason. */
const legacyApprovalResult = (answer: CodexAnswer): CodexRpcReply =>
  answer.behavior === "allow" ? { result: { decision: "approved" } } : { result: { decision: { denied: { rejection: answer.message ?? "The person declined." } } } };

const commandAsk = (id: number | string, params: Json, legacy: boolean): CodexAsk => {
  const names = decisionNames(params.availableDecisions);
  const kind = stringField(params, "kind");
  return {
    id,
    tool: kind === undefined || kind === "" ? "command" : kind,
    input: commandInput(params),
    resultFor: (answer) => (legacy ? legacyApprovalResult(answer) : { result: { decision: answer.behavior === "allow" ? allowDecision(names) : denyDecision(names) } }),
  };
};

const fileAsk = (id: number | string, params: Json, legacy: boolean): CodexAsk => {
  const reason = stringField(params, "reason");
  const grantRoot = stringField(params, "grantRoot");
  return {
    id,
    tool: "file change",
    input: {
      ...(params.fileChanges === undefined ? {} : { fileChanges: params.fileChanges }),
      ...(reason === undefined ? {} : { reason }),
      ...(grantRoot === undefined ? {} : { grantRoot }),
    },
    resultFor: (answer) => (legacy ? legacyApprovalResult(answer) : { result: { decision: answer.behavior === "allow" ? "accept" : "decline" } }),
  };
};

const permissionAsk = (id: number | string, params: Json): CodexAsk => {
  const requested = record(params.permissions) ?? {};
  const reason = stringField(params, "reason");
  return {
    id,
    tool: "permissions",
    input: { permissions: requested, ...(reason === undefined ? {} : { reason }) },
    resultFor: (answer) => ({ result: answer.behavior === "allow" ? { permissions: requested, scope: "turn" } : { permissions: {} } }),
  };
};

const questionAsk = (id: number | string, params: Json): CodexAsk => {
  const questions = (Array.isArray(params.questions) ? params.questions : []).flatMap((item) => {
    const question = record(item);
    if (question === undefined || typeof question.id !== "string" || typeof question.question !== "string") return [];
    const options = (Array.isArray(question.options) ? question.options : []).flatMap((option) => {
      const label = record(option)?.label;
      return typeof label === "string" ? [{ label }] : [];
    });
    return [{ id: question.id, question: question.question, options }];
  });
  return {
    id,
    tool: QUESTION_TOOL,
    input: { questions: questions.map(({ question, options }) => ({ question, options })) },
    resultFor: (answer) => {
      const answers: Record<string, { answers: string[] }> = {};
      for (const question of questions) {
        const chosen = answer.behavior === "allow" ? answer.answers?.[question.question] : (answer.message ?? "The person declined.");
        if (typeof chosen === "string" && chosen !== "") answers[question.id] = { answers: [chosen] };
      }
      return { result: { answers } };
    },
  };
};

const MCP_TOOL_CALL = "mcp_tool_call";

const elicitationAsk = (id: number | string, params: Json): CodexAsk => ({
  id,
  tool: "elicitation",
  input: params,
  ownCatalogCall: params.serverName === MCP_SERVER_NAME && record(params._meta)?.codex_approval_kind === MCP_TOOL_CALL,
  resultFor: (answer) => ({ result: { action: answer.behavior === "allow" ? "accept" : "decline" } }),
});

const parseRequest = (id: number | string, method: string, params: Json): CodexLine => {
  switch (method) {
    case "item/commandExecution/requestApproval":
      return withOptional({ ask: commandAsk(id, params, false) });
    case "item/fileChange/requestApproval":
      return withOptional({ ask: fileAsk(id, params, false) });
    case "item/permissions/requestApproval":
      return withOptional({ ask: permissionAsk(id, params) });
    case "item/tool/requestUserInput":
      return withOptional({ ask: questionAsk(id, params) });
    case "execCommandApproval":
      return withOptional({ ask: commandAsk(id, params, true) });
    case "applyPatchApproval":
      return withOptional({ ask: fileAsk(id, params, true) });
    case "mcpServer/elicitation/request":
      return withOptional({ ask: elicitationAsk(id, params) });
    default:
      return withOptional({ unsupportedRequestId: id });
  }
};

const toolName = (item: Json, fallback: string): string => {
  const tool = typeof item.tool === "string" && item.tool !== "" ? item.tool : fallback;
  const server = typeof item.server === "string" ? item.server : "";
  return server === "" ? tool : `${server}/${tool}`;
};

const itemEvents = (item: Json, completed: boolean): ChatEvent[] => {
  const id = typeof item.id === "string" ? item.id : undefined;
  if (id === undefined) return [];
  const type = item.type;
  if (!completed) {
    if (type === "commandExecution") return [{ kind: "tool-call", id, name: "command", input: { command: commandText(item.command) } }];
    if (type === "fileChange") return [{ kind: "tool-call", id, name: "file change", input: { changes: item.changes } }];
    if (type === "mcpToolCall" || type === "dynamicToolCall") return [{ kind: "tool-call", id, name: toolName(item, "tool"), input: item.arguments }];
    return [];
  }
  if (type === "agentMessage" && typeof item.text === "string" && item.text !== "") return [{ kind: "message", role: "assistant", text: item.text }];
  if (type === "commandExecution" || type === "fileChange" || type === "mcpToolCall" || type === "dynamicToolCall") {
    const status = statusOf(item.status);
    const text = type === "commandExecution" ? describe(item.aggregatedOutput ?? "") : describe(item.error ?? item.result ?? item.status ?? "");
    return [{ kind: "tool-result", id, isError: status === "failed" || status === "declined", text: clip(text) }];
  }
  return [];
};

const turnCompletedEvents = (params: Json): ChatEvent[] => {
  const turn = record(params.turn);
  const status = statusOf(turn?.status);
  const message = record(turn?.error)?.message;
  return [
    { kind: "turn-end", isError: status !== "" && status !== "completed", text: typeof message === "string" ? message : "" },
    { kind: "state", state: SESSION_STATES.idle },
  ];
};

/** Only the session's own tool server failing to start is the person's concern. */
const toolsStartupEvents = (params: Json): ChatEvent[] => {
  if (params.name !== MCP_SERVER_NAME || params.status !== "failed") return [];
  return [{ kind: "error", message: typeof params.error === "string" ? params.error : "the session's tools could not start" }];
};

const parseNotification = (method: string, params: Json): CodexLine => {
  switch (method) {
    case "thread/started": {
      const threadId = record(params.thread)?.id;
      return withOptional(typeof threadId === "string" ? { hostSessionId: threadId } : {});
    }
    case "turn/started":
      return withOptional({ events: [{ kind: "state", state: SESSION_STATES.working }] });
    case "turn/completed":
      return withOptional({ events: turnCompletedEvents(params) });
    case "item/agentMessage/delta": {
      const delta = params.delta;
      return withOptional({ events: typeof delta === "string" && delta !== "" ? [{ kind: "text-delta", text: delta }] : [] });
    }
    case "item/started":
    case "item/completed": {
      const item = record(params.item);
      return withOptional({ events: item === undefined ? [] : itemEvents(item, method === "item/completed") });
    }
    case "mcpServer/startupStatus/updated":
      return withOptional({ events: toolsStartupEvents(params) });
    case "error": {
      const message = record(params.error)?.message;
      return withOptional({ events: [{ kind: "error", message: typeof message === "string" ? message : "Codex reported an error" }] });
    }
    default:
      return withOptional({});
  }
};

const parseResponse = (id: number | string, data: Json): CodexLine => {
  if ("error" in data && !("result" in data)) {
    const message = record(data.error)?.message;
    return withOptional({ response: { id, ok: false, error: typeof message === "string" ? message : "Codex rejected the request" } });
  }
  const threadId = record(record(data.result)?.thread)?.id;
  return withOptional({ response: { id, ok: true, ...(typeof threadId === "string" ? { threadId } : {}) } });
};

/**
 * Reads one line of `codex app-server`. Lines that carry nothing for the screen (account notices,
 * token totals) give no events; a line that is not JSON is an error event, never dropped.
 */
export const parseCodexLine = (line: string): CodexLine => {
  if (line.trim() === "") return withOptional({});
  let parsed: unknown;
  try {
    parsed = JSON.parse(line);
  } catch {
    return withOptional({ events: [{ kind: "error", message: `the agent printed a line that is not JSON: ${line.slice(0, 200)}` }] });
  }
  const data = record(parsed);
  if (data === undefined) return withOptional({});
  const method = typeof data.method === "string" ? data.method : undefined;
  const id = idOf(data);
  if (method !== undefined && id !== undefined) return parseRequest(id, method, paramsOf(data));
  if (method !== undefined) return parseNotification(method, paramsOf(data));
  if (id !== undefined && ("result" in data || "error" in data)) return parseResponse(id, data);
  return withOptional({});
};
