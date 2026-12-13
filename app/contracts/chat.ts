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
  /** The run a run session is bound to; null for any other session. A project alone does not say which run. */
  readonly runId: string | null;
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
  /** For a run session: the run it is for. Left out, the project's only run still going is meant; with several, the start is refused. */
  readonly runId?: string;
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

/** One event of a conversation as it is kept: its number in the conversation, the turn it belongs to and when it happened. */
export interface KeptEvent {
  readonly seq: number;
  readonly turn: number;
  readonly at: string;
  readonly event: ChatEvent;
}

export interface SessionDetail {
  readonly session: ChatSessionSummary;
  /** The transcript read as turns and notes: all a conversation from before events were kept has. */
  readonly entries: readonly TranscriptEntry[];
  readonly pending: readonly PendingAsk[];
  /** Every event kept so far, in order. Pieces of a reply still being written are not kept; `partial` is where it stands. */
  readonly events: readonly KeptEvent[];
  /** The number of the last event published, kept or not: a live event numbered one more follows on without a gap. */
  readonly lastSeq: number;
  readonly turn: number;
  /** The reply and the thinking of the turn in hand, as far as they have arrived. */
  readonly partial: string;
  readonly thinking: string;
  /** The messages written while the agent was busy, waiting their turn. */
  readonly queue: MessageQueue;
}

/** How a waiting message stands: it waits, it is being handed to the agent, or the app cannot tell whether the agent received it. */
export const QUEUED_STATES = { waiting: "waiting", sending: "sending", uncertain: "uncertain" } as const;
export type QueuedState = (typeof QUEUED_STATES)[keyof typeof QUEUED_STATES];

/** How the line goes out: one message at the end of each turn, or all that wait together as one turn. */
export const QUEUE_MODES = { each: "each", together: "together" } as const;
export type QueueMode = (typeof QUEUE_MODES)[keyof typeof QUEUE_MODES];

export interface QueuedMessage {
  readonly id: string;
  readonly text: string;
  readonly state: QueuedState;
}

/** A conversation's line of waiting messages, in the order they go. It is kept with the conversation, so every window and a restart show the same line. */
export interface MessageQueue {
  /** Goes up with every change. A change names the revision it was made from, and one made from an older revision is refused. */
  readonly revision: number;
  readonly mode: QueueMode;
  readonly messages: readonly QueuedMessage[];
}

/** The changes a line takes. */
export const QUEUE_OPS = { add: "add", edit: "edit", remove: "remove", move: "move", clear: "clear", mode: "mode", sendNow: "send-now", settle: "settle" } as const;

/** One change to a line. Every change but `add` carries the `revision` it was made from. */
export type QueueChange =
  | { readonly op: "add"; readonly text: string }
  | { readonly op: "edit"; readonly id: string; readonly text: string; readonly revision: number }
  | { readonly op: "remove"; readonly id: string; readonly revision: number }
  /** Put the message at `to`, counted from 0. */
  | { readonly op: "move"; readonly id: string; readonly to: number; readonly revision: number }
  | { readonly op: "clear"; readonly revision: number }
  | { readonly op: "mode"; readonly mode: QueueMode; readonly revision: number }
  /** Send it now: into the running turn where the agent can take it, else next. */
  | { readonly op: "send-now"; readonly id: string; readonly revision: number }
  /** Settle a message the app cannot vouch for: `again` sends it once more in its turn, otherwise it is taken as delivered. */
  | { readonly op: "settle"; readonly id: string; readonly again: boolean; readonly revision: number };

/** How a message asked to go now went: into the conversation at once, or to the front of the line because this agent cannot be redirected mid-turn. */
export const SEND_NOW_RESULTS = { now: "now", next: "next" } as const;
export type SendNowResult = (typeof SEND_NOW_RESULTS)[keyof typeof SEND_NOW_RESULTS];

export interface QueueResponse {
  readonly queue: MessageQueue;
  readonly went: SendNowResult | null;
}

/** The answer to a message: taken, and whether it went into the line because the agent was busy. */
export interface MessageAccepted {
  readonly accepted: true;
  readonly queued: boolean;
}

/** What moved when a conversation changed where it runs. */
export const SWITCH_PARTS = ["host", "connection", "model", "effort"] as const;
export type SwitchPart = (typeof SWITCH_PARTS)[number];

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
  | { readonly kind: "error"; readonly message: string }
  /** A piece of the agent's thinking as it arrives; the whole follows as `thinking`. */
  | { readonly kind: "thinking-delta"; readonly text: string }
  /** One whole stretch of the agent's thinking. Plain text, never markup. */
  | { readonly kind: "thinking"; readonly text: string }
  /** The host cut the conversation down to a summary and carries on from it; empty until the host gives it. */
  | { readonly kind: "compaction"; readonly summary: string }
  /** The conversation moved; an empty `from` or `to` is the host's own default. */
  | { readonly kind: "switch"; readonly what: SwitchPart; readonly from: string; readonly to: string }
  /** The agent stopped in the middle of a turn; `text` is the reply as far as it got. */
  | { readonly kind: "interrupted"; readonly text: string }
  /** The conversation's line of waiting messages changed; a screen reads it again. */
  | { readonly kind: "line" }
  /** What the host reports about the room the conversation takes; a settled one closes a turn. */
  | ({ readonly kind: "context"; readonly settled: boolean } & ContextReport)
  /** The host's own name for the turn that just began. Nothing is shown for it. */
  | { readonly kind: "host-turn"; readonly id: string }
  /** This conversation carries on from an earlier message of the conversation `from`. */
  | { readonly kind: "rewind"; readonly from: string; readonly how: RewindWay };

/**
 * How a conversation was carried on from an earlier message: the host forked its own
 * conversation there, or a new one was started and told what had been said up to that point.
 */
export const REWIND_WAYS = { fork: "fork", history: "history" } as const;
export type RewindWay = (typeof REWIND_WAYS)[keyof typeof REWIND_WAYS];

/**
 * Carry a conversation on from one of the person's earlier messages, with other words in its
 * place. Only the conversation is rewound: files, commits and what tools did stay as they are.
 */
export interface RewindRequest {
  /** The number, in the conversation, of the person's message to replace. */
  readonly seq: number;
  readonly text: string;
}

/** The conversation that carries on; the one rewound stays in the list as it was. */
export interface RewindResponse {
  readonly session: ChatSessionSummary;
  readonly how: RewindWay;
}

/** The parts of a conversation's room a host can report beside the room in use. */
export const CONTEXT_PARTS = {
  /** Of the room in use, what the host read from its cache. */
  cache: "cache",
  /** What the tools' definitions and results take. */
  tools: "tools",
  /** What the last turn wrote. */
  lastTurn: "last-turn",
  /** Every token the session has used so far, each request counted. */
  sessionTotal: "session-total",
} as const;
export type ContextPart = (typeof CONTEXT_PARTS)[keyof typeof CONTEXT_PARTS];

/**
 * The room a conversation takes in its model's window, as far as the host says. A figure the
 * host does not report is null or left out; nothing is worked out in its place.
 */
export interface ContextReport {
  /** Tokens the conversation holds in the window now. */
  readonly used: number | null;
  /** The window the host says the model has. */
  readonly window: number | null;
  /** The model that answered, by the host's own id. */
  readonly model: string | null;
  readonly parts: Readonly<Partial<Record<ContextPart, number>>>;
}

export const CHAT_PATHS = {
  sessions: "/api/chat/sessions",
  session: (id: string) => `/api/chat/sessions/${encodeURIComponent(id)}`,
  messages: (id: string) => `/api/chat/sessions/${encodeURIComponent(id)}/messages`,
  /** A session's line of waiting messages: each POST is one change to it. */
  queue: (id: string) => `/api/chat/sessions/${encodeURIComponent(id)}/queue`,
  answers: (id: string) => `/api/chat/sessions/${encodeURIComponent(id)}/answers`,
  transcript: (id: string) => `/api/chat/sessions/${encodeURIComponent(id)}/transcript`,
  stop: (id: string) => `/api/chat/sessions/${encodeURIComponent(id)}/stop`,
  /** POST: ask the session's host to compact the conversation now, where it has a way to. */
  compact: (id: string) => `/api/chat/sessions/${encodeURIComponent(id)}/compact`,
  /** POST a `RewindRequest`: carry the conversation on from an earlier message, as a new session. */
  rewind: (id: string) => `/api/chat/sessions/${encodeURIComponent(id)}/rewind`,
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
