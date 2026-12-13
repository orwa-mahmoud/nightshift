/** An agent a chat runs on, by its name. The server says which agents there are. */
export type ChatHost = string;

/** What a session is for: the assistant is about the app; the rest are about one project. */
export const SESSION_PURPOSES = { assistant: "assistant", plan: "plan", run: "run", review: "review", setup: "setup" } as const;
export type SessionPurpose = (typeof SESSION_PURPOSES)[keyof typeof SESSION_PURPOSES];

export const SESSION_STATES = { starting: "starting", working: "working", idle: "idle", ended: "ended" } as const;
export type SessionState = (typeof SESSION_STATES)[keyof typeof SESSION_STATES];

export interface ChatSessionSummary {
  readonly id: string;
  readonly host: ChatHost;
  /** The provider connection; null is the host's default one. */
  readonly connection: string | null;
  readonly model: string | null;
  readonly effort: string | null;
  readonly purpose: SessionPurpose;
  /** The project a project session belongs to; null for the assistant. */
  readonly projectId: string | null;
  readonly title: string;
  readonly state: SessionState;
  readonly createdAt: string;
}

export interface StartSessionRequest {
  readonly host: ChatHost;
  readonly connection?: string;
  readonly model?: string;
  readonly effort?: string;
  readonly purpose: SessionPurpose;
  readonly projectId?: string;
}

/** A change to a running conversation: another host, connection, model or effort. A part left out stays. */
export interface ChangeSessionRequest {
  readonly host?: ChatHost;
  /** A connection of the session's host; null goes back to the host's default one. */
  readonly connection?: string | null;
  /** A model of the session's connection; null goes back to the host's own default. */
  readonly model?: string | null;
  /** An effort the host takes; null goes back to the model's own. */
  readonly effort?: string | null;
}

/** One turn or note of a session's transcript, as the screen shows it when the session reopens. */
export type TranscriptEntry =
  | {
      readonly kind: "message";
      readonly role: "person" | "agent";
      /** The agent that wrote a reply; null for the person, and for replies recorded before hosts were named. */
      readonly host: string | null;
      readonly at: string;
      readonly text: string;
    }
  | { readonly kind: "note"; readonly at: string | null; readonly text: string };

/** A permission or question the agent is waiting on. */
export interface PendingAsk {
  readonly requestId: string;
  readonly tool: string;
  readonly input: unknown;
  readonly questions: readonly { readonly question: string; readonly options: readonly string[] }[] | null;
}

export interface SessionDetail {
  readonly session: ChatSessionSummary;
  readonly entries: readonly TranscriptEntry[];
  readonly pending: readonly PendingAsk[];
}

export const PERMISSION_DECISIONS = { allow: "allow", deny: "deny" } as const;
export type PermissionDecision = (typeof PERMISSION_DECISIONS)[keyof typeof PERMISSION_DECISIONS];

export interface AnswerRequest {
  readonly requestId: string;
  readonly decision: PermissionDecision;
  /** For a question: the chosen answer to each question, keyed by the question's text. */
  readonly answers?: Readonly<Record<string, string>>;
  readonly message?: string;
}

/** One thing a session streams to the screen. */
export type ChatEvent =
  | { readonly kind: "text-delta"; readonly text: string }
  | { readonly kind: "message"; readonly role: "assistant" | "user"; readonly text: string }
  | { readonly kind: "tool-call"; readonly id: string; readonly name: string; readonly input: unknown }
  | { readonly kind: "tool-result"; readonly id: string; readonly isError: boolean; readonly text: string }
  | { readonly kind: "permission-request"; readonly requestId: string; readonly tool: string; readonly input: unknown }
  | {
      readonly kind: "question";
      readonly requestId: string;
      readonly questions: readonly { readonly question: string; readonly options: readonly string[] }[];
    }
  | { readonly kind: "state"; readonly state: SessionState }
  /** The agent stopped waiting for this permission or question, so it no longer needs an answer. */
  | { readonly kind: "ask-closed"; readonly requestId: string }
  | { readonly kind: "turn-end"; readonly isError: boolean; readonly text: string }
  | { readonly kind: "error"; readonly message: string };

export const CHAT_PATHS = {
  sessions: "/api/chat/sessions",
  session: (id: string) => `/api/chat/sessions/${encodeURIComponent(id)}`,
  messages: (id: string) => `/api/chat/sessions/${encodeURIComponent(id)}/messages`,
  answers: (id: string) => `/api/chat/sessions/${encodeURIComponent(id)}/answers`,
  transcript: (id: string) => `/api/chat/sessions/${encodeURIComponent(id)}/transcript`,
  stop: (id: string) => `/api/chat/sessions/${encodeURIComponent(id)}/stop`,
  /** Each session's own MCP endpoint, reachable only with that session's token. */
  mcp: (id: string) => `/api/mcp/sessions/${encodeURIComponent(id)}`,
  mcpPrefix: "/api/mcp/",
  /** Where the screen reports its catalog and the receipts of calls the server forwarded to it. */
  catalogEntries: "/api/catalog/entries",
  catalogReceipts: "/api/catalog/receipts",
} as const;

/** How long an agent may wait on the person's answer to a permission or a question. */
export const PERSON_WAIT_MS = 24 * 60 * 60 * 1000;

/** The MCP server name sessions see; tools are named mcp__<server>__<tool>. */
export const MCP_SERVER_NAME = "nightshift";
export const PERMISSION_TOOL = "permission";
/** The tool name an agent uses when it asks the person a question rather than for permission. */
export const QUESTION_TOOL = "AskUserQuestion";
