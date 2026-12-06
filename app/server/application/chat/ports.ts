import type { ChatEvent, ChatHost, ChatSessionSummary } from "../../../contracts/chat.js";

/** How a session's agent reaches back into the app: its own MCP endpoint and token. */
export interface McpAccess {
  readonly url: string;
  readonly token: string;
}

export interface LaunchOptions {
  readonly sessionId: string;
  readonly cwd: string;
  readonly model: string | null;
  /** The host's own session id to resume, when the session ran before. */
  readonly resumeHostSessionId: string | null;
  readonly mcp: McpAccess;
  /** What the session is for and what it may touch, told to the agent at the start. */
  readonly instructions: string;
  /** Extra environment for the agent's CLI, such as the API key the person saved for it. */
  readonly env: Readonly<Record<string, string>>;
}

/** A running agent process for one session. */
export interface ChatProcess {
  send(text: string): void;
  stop(): Promise<void>;
}

/** The person's answer to a permission or a question. */
export type PersonAnswer =
  | { readonly behavior: "allow"; readonly updatedInput?: unknown }
  | { readonly behavior: "deny"; readonly message: string };

export interface ProcessCallbacks {
  onEvent(event: ChatEvent): void;
  onHostSessionId(id: string): void;
  onExit(code: number | null, detail: string): void;
  /** The host asked on its own stream, rather than through the permission tool. */
  askPerson?(tool: string, input: unknown): Promise<PersonAnswer>;
}

/** One agent's way of running a conversation. Every host plugs in through this shape. */
export interface ChatConnector {
  readonly host: ChatHost;
  launch(options: LaunchOptions, callbacks: ProcessCallbacks): ChatProcess;
}

export interface StoredSession {
  readonly summary: ChatSessionSummary;
  readonly hostSessionId: string | null;
  readonly cwd: string;
}

/** Sessions and their transcripts, kept in the person's app folder, never in a project. */
export interface SessionStore {
  list(): Promise<StoredSession[]>;
  save(session: StoredSession): Promise<void>;
  appendTranscript(sessionId: string, markdown: string): Promise<void>;
  readTranscript(sessionId: string): Promise<string | undefined>;
}
