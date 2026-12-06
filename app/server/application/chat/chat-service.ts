import { randomBytes, randomUUID, timingSafeEqual } from "node:crypto";
import type {
  AnswerRequest,
  ChatEvent,
  ChatHost,
  ChatSessionSummary,
  SessionState,
  StartSessionRequest,
  ChangeSessionRequest,
  PendingAsk,
  SessionDetail,
} from "../../../contracts/chat.js";
import { PERMISSION_DECISIONS, QUESTION_TOOL, SESSION_PURPOSES, SESSION_STATES } from "../../../contracts/chat.js";
import { EVENT_TYPES } from "../../../contracts/events.js";
import { sessionInstructions } from "../../domain/chat/instructions.js";
import { handoffContext, hostChangeLine, parseTranscript, transcriptHeader, transcriptLines } from "../../domain/chat/transcript.js";
import type { EventHub } from "../event-hub.js";
import type { Logger } from "../ports.js";
import type { ChatConnector, ChatProcess, PersonAnswer, SessionStore, StoredSession } from "./ports.js";

const TOKEN_BYTES = 32;
/** How much of the first message becomes the conversation's title. */
const TITLE_CHARS = 60;

/** A new conversation's title until its first message names it: its purpose, and its project. */
const startingTitle = (purpose: string, projectName: string | null): string => (projectName === null ? purpose : `${purpose} · ${projectName}`);

/** The title a conversation takes from its first message, keeping its project in front. */
const titleFrom = (text: string, projectName: string | null): string => {
  const line = text.replace(/\s+/g, " ").trim();
  const short = line.length > TITLE_CHARS ? `${line.slice(0, TITLE_CHARS - 1)}…` : line;
  return projectName === null ? short : `${projectName}: ${short}`;
};

export class UnknownSessionError extends Error {
  constructor(readonly sessionId: string) {
    super(`no chat session ${sessionId}`);
    this.name = "UnknownSessionError";
  }
}

export class ChatRequestError extends Error {
  constructor(message: string) {
    super(message);
    this.name = "ChatRequestError";
  }
}

interface LiveSession {
  stored: StoredSession;
  process: ChatProcess | undefined;
  readonly token: string;
  readonly pending: Map<string, { resolve: (answer: PersonAnswer) => void; input: unknown; tool: string }>;
  /** What the next agent is told about the conversation so far, when it cannot resume it itself. */
  handoff: string | null;
  /** Cancels the stop that ends an idle agent's process. */
  idleTimer: (() => void) | undefined;
  /** The process is ending because it sat idle; the conversation itself stays ready. */
  stoppingIdle: boolean;
}

interface Dependencies {
  readonly connectors: readonly ChatConnector[];
  readonly store: SessionStore;
  readonly events: EventHub;
  readonly logger: Logger;
  readonly now: () => Date;
  /** The folder a session works in: its project, or the person's home for the assistant. */
  readonly folderFor: (projectId: string | null) => { readonly path: string; readonly name: string | null } | undefined;
  readonly mcpUrlFor: (sessionId: string) => string;
  /** The environment an agent's CLI starts with, such as its saved API key. */
  readonly environmentFor: (host: ChatHost) => Readonly<Record<string, string>>;
  /** How long an agent may sit idle before its process ends; the next message resumes the host's conversation. */
  readonly idleStopMs: number;
  readonly setTimer: (callback: () => void, ms: number) => () => void;
}

interface QuestionInput {
  readonly questions: readonly { readonly question: string; readonly options: readonly { readonly label: string }[] }[];
}

const isQuestionInput = (input: unknown): input is QuestionInput =>
  typeof input === "object" && input !== null && "questions" in input && Array.isArray((input).questions);

/** The model a change leaves the session on: the one asked for, else none on a new host, else the current one. */
const modelAfterChange = (request: ChangeSessionRequest, current: ChatSessionSummary): string | null => {
  if (request.model !== undefined) return request.model;
  const movesHost = request.host !== undefined && request.host !== current.host;
  return movesHost ? null : current.model;
};

/**
 * Chat sessions on any connected agent. Each session keeps a transcript in the person's app folder,
 * streams its events to the screen, asks the person about every permission and question its agent
 * raises, and resumes the host's own conversation after the app restarts.
 */
export class ChatService {
  readonly #deps: Dependencies;
  readonly #sessions = new Map<string, LiveSession>();

  constructor(deps: Dependencies) {
    this.#deps = deps;
  }

  /** Loads the sessions kept from earlier runs of the app; none of them has a running agent yet. */
  async load(): Promise<void> {
    for (const stored of await this.#deps.store.list()) {
      const summary = { ...stored.summary, state: SESSION_STATES.ended };
      this.#sessions.set(stored.summary.id, { stored: { ...stored, summary }, process: undefined, token: this.#newToken(), pending: new Map(), handoff: null, idleTimer: undefined, stoppingIdle: false });
    }
  }

  list(): ChatSessionSummary[] {
    return [...this.#sessions.values()].map((session) => session.stored.summary).sort((a, b) => b.createdAt.localeCompare(a.createdAt));
  }

  async start(request: StartSessionRequest): Promise<ChatSessionSummary> {
    if (!this.#deps.connectors.some((connector) => connector.host === request.host)) {
      throw new ChatRequestError(`chat on ${request.host} is not available yet`);
    }
    const projectId = request.purpose === SESSION_PURPOSES.assistant ? null : (request.projectId ?? null);
    if (request.purpose !== SESSION_PURPOSES.assistant && projectId === null) {
      throw new ChatRequestError(`a ${request.purpose} session needs a project`);
    }
    const folder = this.#deps.folderFor(projectId);
    if (folder === undefined) throw new ChatRequestError(`no project ${projectId ?? ""} in the person's project list`);
    const createdAt = this.#deps.now().toISOString();
    const summary: ChatSessionSummary = {
      id: randomUUID(),
      host: request.host,
      model: request.model ?? null,
      purpose: request.purpose,
      projectId,
      title: startingTitle(request.purpose, folder.name),
      state: SESSION_STATES.idle,
      createdAt,
    };
    const stored: StoredSession = { summary, hostSessionId: null, cwd: folder.path };
    await this.#deps.store.save(stored);
    await this.#deps.store.appendTranscript(summary.id, transcriptHeader(summary));
    this.#sessions.set(summary.id, { stored, process: undefined, token: this.#newToken(), pending: new Map(), handoff: null, idleTimer: undefined, stoppingIdle: false });
    return summary;
  }

  /** Sends the person's message, starting or resuming the session's agent when it is not running. */
  async send(sessionId: string, text: string): Promise<void> {
    if (text.trim() === "") throw new ChatRequestError("a message needs some text");
    const session = this.#get(sessionId);
    if (session.process === undefined && session.stored.hostSessionId === null) {
      session.handoff = handoffContext((await this.#deps.store.readTranscript(sessionId)) ?? "");
    }
    const projectName = this.#deps.folderFor(session.stored.summary.projectId)?.name ?? null;
    if (session.stored.summary.title === startingTitle(session.stored.summary.purpose, projectName)) {
      session.stored = { ...session.stored, summary: { ...session.stored.summary, title: titleFrom(text, projectName) } };
      await this.#deps.store.save(session.stored);
    }
    await this.#record(session, { kind: "message", role: "user", text });
    session.process ??= this.#launch(session);
    await this.#setState(session, SESSION_STATES.working);
    session.process.send(text);
  }

  answer(sessionId: string, request: AnswerRequest): void {
    const session = this.#get(sessionId);
    const waiting = session.pending.get(request.requestId);
    if (waiting === undefined) throw new ChatRequestError(`no question or permission ${request.requestId} is waiting in session ${sessionId}`);
    session.pending.delete(request.requestId);
    if (request.decision === PERMISSION_DECISIONS.deny) {
      waiting.resolve({ behavior: "deny", message: request.message ?? "The person declined." });
      return;
    }
    if (request.answers !== undefined) {
      const input = typeof waiting.input === "object" && waiting.input !== null && !Array.isArray(waiting.input) ? waiting.input : {};
      waiting.resolve({ behavior: "allow", updatedInput: { ...input, answers: request.answers } });
      return;
    }
    waiting.resolve({ behavior: "allow" });
  }

  /** The agent's permission tool asks; the person answers on the screen. */
  async requestPermission(sessionId: string, token: string, tool: string, input: unknown, signal?: AbortSignal): Promise<PersonAnswer> {
    const session = this.#get(sessionId);
    if (!this.tokenMatches(sessionId, token)) throw new ChatRequestError(`the token does not belong to session ${sessionId}`);
    const requestId = randomUUID();
    const answer = new Promise<PersonAnswer>((resolve) => session.pending.set(requestId, { resolve, input, tool }));
    signal?.addEventListener("abort", () => {
      const waiting = session.pending.get(requestId);
      if (waiting === undefined) return;
      session.pending.delete(requestId);
      waiting.resolve({ behavior: "deny", message: "The agent stopped waiting for an answer." });
      this.#publish(session, { kind: "ask-closed", requestId }, this.#deps.now().toISOString());
    });
    if (tool === QUESTION_TOOL && isQuestionInput(input)) {
      await this.#record(session, {
        kind: "question",
        requestId,
        questions: input.questions.map((question) => ({ question: question.question, options: question.options.map((option) => option.label) })),
      });
    } else {
      await this.#record(session, { kind: "permission-request", requestId, tool, input });
    }
    return answer;
  }

  tokenMatches(sessionId: string, token: string): boolean {
    const session = this.#sessions.get(sessionId);
    if (session === undefined) return false;
    const a = Buffer.from(token);
    const b = Buffer.from(session.token);
    return a.length === b.length && timingSafeEqual(a, b);
  }

  session(sessionId: string): ChatSessionSummary {
    return this.#get(sessionId).stored.summary;
  }

  /** The session with its turns so far and whatever its agent is waiting on. */
  async detail(sessionId: string): Promise<SessionDetail> {
    const session = this.#get(sessionId);
    const pending: PendingAsk[] = [...session.pending.entries()].map(([requestId, waiting]) => ({
      requestId,
      tool: waiting.tool,
      input: waiting.input,
      questions:
        waiting.tool === QUESTION_TOOL && isQuestionInput(waiting.input)
          ? waiting.input.questions.map((question) => ({ question: question.question, options: question.options.map((option) => option.label) }))
          : null,
    }));
    return { session: session.stored.summary, entries: parseTranscript((await this.#deps.store.readTranscript(sessionId)) ?? ""), pending };
  }

  /**
   * Moves the conversation to another host or model. The running agent stops; the next message
   * starts the new one. Another host cannot resume this host's conversation, so it is handed the
   * transcript instead, and the transcript notes the move.
   */
  async change(sessionId: string, request: ChangeSessionRequest): Promise<ChatSessionSummary> {
    const session = this.#get(sessionId);
    const current = session.stored.summary;
    const host = request.host ?? current.host;
    if (!this.#deps.connectors.some((connector) => connector.host === host)) throw new ChatRequestError(`chat on ${host} is not available yet`);
    const model = modelAfterChange(request, current);
    if (host === current.host && model === current.model) return current;
    await this.stopSession(sessionId);
    const movedHost = host !== current.host;
    if (movedHost) await this.#deps.store.appendTranscript(sessionId, hostChangeLine(current.host, host, this.#deps.now().toISOString()));
    session.stored = { ...session.stored, hostSessionId: movedHost ? null : session.stored.hostSessionId, summary: { ...current, host, model, state: SESSION_STATES.idle } };
    await this.#deps.store.save(session.stored);
    this.#publish(session, { kind: "state", state: SESSION_STATES.idle }, this.#deps.now().toISOString());
    return session.stored.summary;
  }

  async transcript(sessionId: string): Promise<string> {
    this.#get(sessionId);
    return (await this.#deps.store.readTranscript(sessionId)) ?? "";
  }

  /** Ends one session's agent, as closing the app would; its transcript stays. */
  async stopSession(sessionId: string): Promise<void> {
    const session = this.#get(sessionId);
    for (const waiting of session.pending.values()) waiting.resolve({ behavior: "deny", message: "The run was stopped." });
    session.pending.clear();
    await session.process?.stop();
    session.process = undefined;
  }

  async stopAll(): Promise<void> {
    await Promise.all(
      [...this.#sessions.values()].map(async (session) => {
        for (const waiting of session.pending.values()) waiting.resolve({ behavior: "deny", message: "The app is closing." });
        session.pending.clear();
        await session.process?.stop();
        session.process = undefined;
      }),
    );
  }

  #launch(session: LiveSession): ChatProcess {
    const summary = session.stored.summary;
    const connector = this.#deps.connectors.find((candidate) => candidate.host === summary.host);
    if (connector === undefined) throw new ChatRequestError(`chat on ${summary.host} is not available`);
    const folder = this.#deps.folderFor(summary.projectId);
    return connector.launch(
      {
        sessionId: summary.id,
        cwd: session.stored.cwd,
        model: summary.model,
        resumeHostSessionId: session.stored.hostSessionId,
        mcp: { url: this.#deps.mcpUrlFor(summary.id), token: session.token },
        instructions: [sessionInstructions(summary.purpose, folder?.name ?? null), session.handoff].filter((part) => part !== null).join("\n\n"),
        env: this.#deps.environmentFor(summary.host),
      },
      {
        askPerson: (tool, input) => this.requestPermission(summary.id, session.token, tool, input),
        onEvent: (event) => {
          void this.#record(session, event).catch((error: unknown) => { this.#deps.logger.error({ err: error, session: summary.id }, "recording a chat event failed"); },
          );
        },
        onHostSessionId: (id) => {
          if (session.stored.hostSessionId === id) return;
          session.stored = { ...session.stored, hostSessionId: id };
          void this.#deps.store.save(session.stored).catch((error: unknown) => { this.#deps.logger.error({ err: error, session: summary.id }, "saving the chat session failed"); },
          );
        },
        onExit: (code, detail) => {
          session.process = undefined;
          for (const waiting of session.pending.values()) waiting.resolve({ behavior: "deny", message: "The agent stopped." });
          session.pending.clear();
          if (code !== 0 && code !== null) {
            this.#deps.logger.error({ session: summary.id, host: summary.host, code, detail }, "the chat agent exited with an error");
            void this.#record(session, { kind: "error", message: `${summary.host} stopped (exit ${String(code)}): ${detail}` });
          }
          const endedIdle = session.stoppingIdle;
          session.stoppingIdle = false;
          void this.#setState(session, endedIdle ? SESSION_STATES.idle : SESSION_STATES.ended);
        },
      },
    );
  }

  async #record(session: LiveSession, event: ChatEvent): Promise<void> {
    const at = this.#deps.now().toISOString();
    if (event.kind === "state") {
      await this.#setState(session, event.state);
      return;
    }
    this.#publish(session, event, at);
    const lines = transcriptLines(event, at, session.stored.summary.host);
    if (lines !== "") await this.#deps.store.appendTranscript(session.stored.summary.id, lines);
  }

  async #setState(session: LiveSession, state: SessionState): Promise<void> {
    session.idleTimer?.();
    session.idleTimer = undefined;
    if (state === SESSION_STATES.idle && session.process !== undefined) {
      session.idleTimer = this.#deps.setTimer(() => void this.#stopIdle(session), this.#deps.idleStopMs);
    }
    if (session.stored.summary.state === state) return;
    session.stored = { ...session.stored, summary: { ...session.stored.summary, state } };
    this.#publish(session, { kind: "state", state }, this.#deps.now().toISOString());
    await this.#deps.store.save(session.stored);
  }

  /** An agent left idle long enough gives its process back; its conversation resumes on the next message. */
  async #stopIdle(session: LiveSession): Promise<void> {
    session.idleTimer = undefined;
    if (session.process === undefined || session.pending.size > 0 || session.stored.summary.state !== SESSION_STATES.idle) return;
    session.stoppingIdle = true;
    try {
      await session.process.stop();
    } catch (error) {
      this.#deps.logger.error({ err: error, session: session.stored.summary.id }, "stopping an idle agent failed");
    }
  }

  #publish(session: LiveSession, event: ChatEvent, at: string): void {
    this.#deps.events.publish({ type: EVENT_TYPES.chat, sessionId: session.stored.summary.id, session: session.stored.summary, event, at });
  }

  #get(sessionId: string): LiveSession {
    const session = this.#sessions.get(sessionId);
    if (session === undefined) throw new UnknownSessionError(sessionId);
    return session;
  }

  #newToken(): string {
    return randomBytes(TOKEN_BYTES).toString("base64url");
  }

  hosts(): ChatHost[] {
    return this.#deps.connectors.map((connector) => connector.host);
  }
}
