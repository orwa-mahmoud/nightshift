import type { ApprovalPolicy, AskAbout, AskAnswer, GivenAnswer } from "./catalog.js";
import type { EffectiveCharacter } from "./characters.js";
import type { DelegationChange } from "./delegation.js";
import type { SkillRef } from "./skills.js";

/** What a session is for: the assistant is about the app; the rest are about one project. */
export const SESSION_PURPOSES = { assistant: "assistant", plan: "plan", shift: "shift", review: "review", setup: "setup" } as const;
export type SessionPurpose = (typeof SESSION_PURPOSES)[keyof typeof SESSION_PURPOSES];

export const SESSION_STATES = { starting: "starting", working: "working", idle: "idle", ended: "ended" } as const;
export type SessionState = (typeof SESSION_STATES)[keyof typeof SESSION_STATES];

export interface ChatSessionSummary {
  readonly id: string;
  /** The agent the chat runs on, by its name. The server says which agents there are. */
  readonly host: string;
  /** The provider connection; null is the host's default one. */
  readonly connection: string | null;
  readonly model: string | null;
  readonly effort: string | null;
  readonly purpose: SessionPurpose;
  /** The project a project session belongs to; null for the assistant. */
  readonly projectId: string | null;
  /** The shift a shift session is bound to; null for any other session. A project alone does not say which shift. */
  readonly shiftId: string | null;
  readonly title: string;
  readonly state: SessionState;
  readonly createdAt: string;
  /** The character that applies to this session, and where it was chosen; none by default. */
  readonly character: EffectiveCharacter;
  /** Which of its agent's changes to Nightshift's records the person is asked about first; the person's setting as it stood when the conversation began, until they choose for this one. */
  readonly askBefore: ApprovalPolicy;
  /**
   * Whether its agent is in its own plan mode: it reads and thinks, and changes nothing until the
   * person accepts its plan, which ends the mode. Only an agent whose `chatPlanMode` says so has one.
   */
  readonly planMode: boolean;
  /** The skills the person chose for this conversation, beside its character's own. One whose source is gone stays here and is not told to the agent. */
  readonly skills: readonly SkillRef[];
}

export interface StartSessionRequest {
  readonly host: string;
  readonly connection?: string;
  readonly model?: string;
  readonly effort?: string;
  readonly purpose: SessionPurpose;
  readonly projectId?: string;
  /** For a shift session: the shift it is for. Left out, the project's only shift still going is meant; with several, the start is refused. */
  readonly shiftId?: string;
  /** For a conversation that asks otherwise than the person's setting. Only the person's own click is honoured. */
  readonly askBefore?: ApprovalPolicy;
  /** Start in the agent's own plan mode; refused for an agent that has none. */
  readonly planMode?: boolean;
  /** The skills the conversation starts with. */
  readonly skills?: readonly SkillRef[];
}

/** A conversation's new name: PATCHed to `CHAT_PATHS.session` on its own. DELETE there removes the app's copy. */
export interface RenameSessionRequest {
  readonly title: string;
}

/** Which of its agent's changes the person is asked about first: PATCHed to `CHAT_PATHS.session` on its own. Only the person's own click is honoured. */
export interface AskBeforeRequest {
  readonly askBefore: ApprovalPolicy;
}

/** Turns the agent's own plan mode on or off: PATCHed to `CHAT_PATHS.session` on its own. Only the person's own click is honoured. */
export interface PlanModeRequest {
  readonly planMode: boolean;
}

/** The skills chosen for a conversation, all of them: PATCHed to `CHAT_PATHS.session` on its own. The agent is told with the next message. */
export interface SessionSkillsRequest {
  readonly skills: readonly SkillRef[];
}

export interface AnswerAskRequest {
  readonly answer: GivenAnswer;
  /** What the person allows from now on, with an answer beyond this once. */
  readonly delegation?: DelegationChange;
}

/** A change to a running conversation: another host, connection, model or effort. A part left out stays. */
export interface ChangeSessionRequest {
  readonly host?: string;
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
  /** Each question with the answers its agent offers; `other` when it also takes words of the person's own. */
  readonly questions: readonly { readonly question: string; readonly options: readonly string[]; readonly other: boolean }[] | null;
  /** The plan the agent asks the person to accept, as Markdown, when that is what it asks; null for anything else. Allowing it accepts the plan and ends the plan mode; a denial's `message` says what to change. */
  readonly plan: string | null;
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

/**
 * How a waiting message stands: it waits, it is being handed to the agent, the app cannot tell
 * whether the agent received it, or it is held because a file it carries was gone when its turn
 * came. A held message keeps the line behind it until it is edited, its file is taken off or
 * put back, or it is removed; nothing of it is sent in part.
 */
export const QUEUED_STATES = { waiting: "waiting", sending: "sending", uncertain: "uncertain", held: "held" } as const;
export type QueuedState = (typeof QUEUED_STATES)[keyof typeof QUEUED_STATES];

/** How the line goes out: one message at the end of each turn, or all that wait together as one turn. */
export const QUEUE_MODES = { each: "each", together: "together" } as const;
export type QueueMode = (typeof QUEUE_MODES)[keyof typeof QUEUE_MODES];

export interface QueuedMessage {
  readonly id: string;
  readonly text: string;
  readonly state: QueuedState;
  /** What it carries, in order, each as it stands now. */
  readonly attachments: readonly ChatAttachment[];
}

/** A conversation's line of waiting messages, in the order they go. It is kept with the conversation, so every window and a restart show the same line. */
export interface MessageQueue {
  /** Goes up with every change. A change names the revision it was made from, and one made from an older revision is refused. */
  readonly revision: number;
  readonly mode: QueueMode;
  readonly messages: readonly QueuedMessage[];
}

/** The changes a line takes. `add` and `edit` may name the attachments the message carries, by id; an `edit` that names them replaces the list. */
export const QUEUE_OPS = { add: "add", edit: "edit", remove: "remove", move: "move", clear: "clear", mode: "mode", sendNow: "send-now", settle: "settle" } as const;

/** One change to a line. Every change but `add` carries the `revision` it was made from. */
export type QueueChange =
  | { readonly op: "add"; readonly text: string; readonly attachments?: readonly string[] }
  | { readonly op: "edit"; readonly id: string; readonly text: string; readonly attachments?: readonly string[]; readonly revision: number }
  | { readonly op: "remove"; readonly id: string; readonly revision: number }
  /** Put the message at `to`, counted from 0. */
  | { readonly op: "move"; readonly id: string; readonly to: number; readonly revision: number }
  | { readonly op: "clear"; readonly revision: number }
  | { readonly op: "mode"; readonly mode: QueueMode; readonly revision: number }
  /** Send it now: into the running turn where the agent can take it, else next. */
  | { readonly op: "send-now"; readonly id: string; readonly revision: number }
  /**
   * Settle a message the app cannot vouch for: `again` sends it once more in its turn, otherwise
   * it is taken as delivered. For a held message, `again` tries it once more, as when its file is
   * back where it was.
   */
  | { readonly op: "settle"; readonly id: string; readonly again: boolean; readonly revision: number };

/** How a message asked to go now went: into the conversation at once, or to the front of the line because this agent cannot be redirected mid-turn. */
export const SEND_NOW_RESULTS = { now: "now", next: "next" } as const;
export type SendNowResult = (typeof SEND_NOW_RESULTS)[keyof typeof SEND_NOW_RESULTS];

export interface QueueResponse {
  readonly queue: MessageQueue;
  readonly went: SendNowResult | null;
}

/** A message the person sends: its words and what it carries, by attachment id. A message needs words or an attachment. */
export interface SendMessageRequest {
  readonly text: string;
  readonly attachments?: readonly string[];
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
  /** For a question: the answer to each, an option or the person's own words, keyed by the question's text. */
  readonly answers?: Readonly<Record<string, string>>;
  readonly message?: string;
}

/** One thing a session streams to the screen. */
export type ChatEvent =
  | { readonly kind: "text-delta"; readonly text: string }
  | { readonly kind: "message"; readonly role: "assistant" | "user"; readonly text: string }
  /** What the person's message of this turn carried, and how each went to the agent. */
  | { readonly kind: "attachments"; readonly items: readonly SentAttachment[] }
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
  /** The agent refused the turn: it is not signed in, or its sign-in or key is no longer good. */
  | { readonly kind: "sign-in-needed" }
  /** The agent refused to work in `folder` until the person tells it to trust it; `command`, typed in a terminal, is where it asks. */
  | { readonly kind: "trust-needed"; readonly folder: string; readonly command: string }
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
  | { readonly kind: "rewind"; readonly from: string; readonly how: RewindWay }
  /** A change the agent asked to make was put to the person: how they answered, and whether it was made. */
  | { readonly kind: "approval"; readonly key: string; readonly description: string; readonly about: AskAbout; readonly answer: AskAnswer; readonly done: boolean; readonly said: string | null }
  /** From here the agent acts as this character, or as none; its name, host and model as they were then. */
  | { readonly kind: "character"; readonly character: string | null; readonly name: string | null; readonly host: string; readonly model: string | null }
  /** From here the agent works with these skills of the person's choice, in its own plan mode or out of it. */
  | { readonly kind: "planning"; readonly planMode: boolean; readonly skills: readonly SkillRef[] }
  /** The person accepted the plan the agent put to them, as Markdown. */
  | { readonly kind: "plan-accepted"; readonly plan: string };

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

/**
 * What a message carries besides its words: a file the person dropped, pasted or picked, which the
 * app keeps in the conversation's own folder, or one of the project's own records, which stays
 * where it is and goes by its path.
 */
export const ATTACHMENT_KINDS = { upload: "upload", record: "record" } as const;
export type AttachmentKind = (typeof ATTACHMENT_KINDS)[keyof typeof ATTACHMENT_KINDS];

/** The project's own records a message can carry, each one click away. Evidence may be a folder. */
export const RECORD_ATTACHMENTS = { receipt: "receipt", decision: "decision", plan: "plan", evidence: "evidence", shiftLog: "shift-log" } as const;
export type RecordAttachment = (typeof RECORD_ATTACHMENTS)[keyof typeof RECORD_ATTACHMENTS];

/** How an attachment reaches the agent: as an image it sees in the message, or as a path on the app's computer that it reads. */
export const ATTACHMENT_DELIVERIES = { image: "image", path: "path" } as const;
export type AttachmentDelivery = (typeof ATTACHMENT_DELIVERIES)[keyof typeof ATTACHMENT_DELIVERIES];

/**
 * Why an attachment cannot go to the conversation's agent: it is larger than a limit the person
 * set, it is gone from where it was kept, or the agent cannot read files on the app's computer and
 * its host offers no other way to receive one.
 */
export const ATTACHMENT_REFUSALS = { personLimit: "person-limit", missing: "missing", unreachable: "unreachable" } as const;
export type AttachmentRefusalCode = (typeof ATTACHMENT_REFUSALS)[keyof typeof ATTACHMENT_REFUSALS];

export interface AttachmentRefusal {
  readonly code: AttachmentRefusalCode;
  /** For `person-limit`: the limit, in bytes. */
  readonly limit: number | null;
}

/** An attachment as it stands now, against the conversation's agent as it is now. */
export interface ChatAttachment {
  readonly id: string;
  readonly kind: AttachmentKind;
  /** What the person sees it called: the file's own name, or the name a record was picked by. */
  readonly name: string;
  readonly mediaType: string;
  /** Its size when it was attached; zero for a folder. */
  readonly bytes: number;
  /** Where it is on the app's computer: the copy in the conversation's folder, or the record itself. */
  readonly path: string;
  /** Which record it is; null for an upload. */
  readonly record: RecordAttachment | null;
  /** Whether it is still where it was kept. */
  readonly present: boolean;
  /** How it would go to the agent now; null when it cannot go. */
  readonly delivery: AttachmentDelivery | null;
  /** Why it cannot go; null when it can. */
  readonly refusal: AttachmentRefusal | null;
}

/** What one attachment of a sent message was, and how it went. */
export interface SentAttachment {
  readonly id: string;
  readonly kind: AttachmentKind;
  readonly name: string;
  readonly mediaType: string;
  readonly bytes: number;
  readonly path: string;
  readonly record: RecordAttachment | null;
  readonly delivery: AttachmentDelivery;
}

/** Attach one of the project's records by its path inside the project, as the record views name it. Only a record inside the project's records folder is taken. */
export interface AttachRecordRequest {
  readonly record: RecordAttachment;
  readonly path: string;
  /** What the person knows the record by; without one it goes by its file's name. */
  readonly name?: string;
}

/**
 * The query parameter that names an uploaded file. A file is uploaded as the request's body, with
 * its own media type as the content type; any size is taken, up to a limit the person set.
 */
export const ATTACHMENT_NAME_PARAM = "name";

/**
 * A message that cannot go as it is: each attachment that is gone or refused, as it stands. The
 * message is not sent, in whole or in part, and the composer keeps it to change.
 */
export interface AttachmentsRefused {
  readonly error: "attachments-refused";
  readonly attachments: readonly ChatAttachment[];
}

export const CHAT_PATHS = {
  sessions: "/api/chat/sessions",
  session: (id: string) => `/api/chat/sessions/${encodeURIComponent(id)}`,
  messages: (id: string) => `/api/chat/sessions/${encodeURIComponent(id)}/messages`,
  /** POST a file as the body (named by `ATTACHMENT_NAME_PARAM`), or an `AttachRecordRequest` as JSON: answers the `ChatAttachment`. */
  attachments: (id: string) => `/api/chat/sessions/${encodeURIComponent(id)}/attachments`,
  /** GET an attached image as itself, for its preview; DELETE an attachment no message carries yet. */
  attachment: (id: string, attachment: string) => `/api/chat/sessions/${encodeURIComponent(id)}/attachments/${encodeURIComponent(attachment)}`,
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
  /** GET the changes the person is asked about now, a `HeldCallsResponse`. */
  catalogAsks: "/api/catalog/asks",
  /** POST the person's answer to one, an `AnswerAskRequest`. Only the person's own click is honoured. */
  catalogAsk: (callId: string) => `/api/catalog/asks/${encodeURIComponent(callId)}`,
} as const;

/** How long an agent may wait on the person's answer to a permission or a question. */
export const PERSON_WAIT_MS = 24 * 60 * 60 * 1000;

/** The MCP server name sessions see; tools are named mcp__<server>__<tool>. */
export const MCP_SERVER_NAME = "nightshift";
export const PERMISSION_TOOL = "permission";
/** The tool name an agent uses when it asks the person a question rather than for permission. */
export const QUESTION_TOOL = "AskUserQuestion";
