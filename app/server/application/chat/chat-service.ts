import { randomBytes, randomUUID, timingSafeEqual } from "node:crypto";
import type {
  AnswerRequest,
  ChatEvent,
  ChatHost,
  ChatSessionSummary,
  SessionState,
  StartSessionRequest,
} from "../../../contracts/chat.js";
import { PERMISSION_DECISIONS, SESSION_PURPOSES, SESSION_STATES } from "../../../contracts/chat.js";
import { EVENT_TYPES } from "../../../contracts/events.js";
import { sessionInstructions } from "../../domain/chat/instructions.js";
import { transcriptHeader, transcriptLines } from "../../domain/chat/transcript.js";
import type { EventHub } from "../event-hub.js";
import type { Logger } from "../ports.js";
import type { AgentAnswer, AgentAsk, ChatConnector, ChatProcess, SessionStore, StoredSession } from "./ports.js";

/** The tool name Claude Code uses for questions it asks the person. */
export const QUESTION_TOOL = "AskUserQuestion";
const TOKEN_BYTES = 32;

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

/** The answer a permission tool returns to the agent. */
export type PermissionAnswer =
  | { readonly behavior: "allow"; readonly updatedInput?: unknown }
  | { readonly behavior: "deny"; readonly message: string };

interface LiveSession {
  stored: StoredSession;
  process: ChatProcess | undefined;
  readonly token: string;
  readonly pending: Map<string, { resolve: (answer: PermissionAnswer) => void; input: unknown; tool: string }>;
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
}

interface QuestionInput {
  readonly questions: readonly { readonly question: string; readonly options: readonly { readonly label: string }[] }[];
}

const isQuestionInput = (input: unknown): input is QuestionInput =>
  typeof input === "object" && input !== null && "questions" in input && Array.isArray((input as { questions: unknown }).questions);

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
      this.#sessions.set(stored.summary.id, { stored: { ...stored, summary }, process: undefined, token: this.#newToken(), pending: new Map() });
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
      title: folder.name === null ? request.purpose : `${request.purpose} · ${folder.name}`,
      state: SESSION_STATES.idle,
      createdAt,
    };
    const stored: StoredSession = { summary, hostSessionId: null, cwd: folder.path };
    await this.#deps.store.save(stored);
    await this.#deps.store.appendTranscript(summary.id, transcriptHeader(summary));
    this.#sessions.set(summary.id, { stored, process: undefined, token: this.#newToken(), pending: new Map() });
    return summary;
  }

  /** Sends the person's message, starting or resuming the session's agent when it is not running. */
  async send(sessionId: string, text: string): Promise<void> {
    if (text.trim() === "") throw new ChatRequestError("a message needs some text");
    const session = this.#get(sessionId);
    await this.#record(session, { kind: "message", role: "user", text });
    if (session.process === undefined) session.process = this.#launch(session);
    await this.#setState(session, SESSION_STATES.working);
    session.process.send(text);
  }

  async answer(sessionId: string, request: AnswerRequest): Promise<void> {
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

  /** An agent that asks on its own stream, rather than through the permission tool. */
  async #askPerson(session: LiveSession, ask: AgentAsk): Promise<AgentAnswer> {
    const requestId = randomUUID();
    const answer = new Promise<PermissionAnswer>((resolve) => session.pending.set(requestId, { resolve, input: ask.input, tool: ask.tool }));
    if (ask.questions !== undefined && ask.questions.length > 0) {
      await this.#record(session, { kind: "question", requestId, questions: ask.questions });
    } else {
      await this.#record(session, { kind: "permission-request", requestId, tool: ask.tool, input: ask.input });
    }
    const settled = await answer;
    if (settled.behavior === "deny") return { decision: "deny", message: settled.message };
    const updated = settled.behavior === "allow" ? settled.updatedInput : undefined;
    const answers = updated !== undefined && typeof updated === "object" && updated !== null && "answers" in updated ? updated.answers : undefined;
    if (typeof answers !== "object" || answers === null || Array.isArray(answers)) return { decision: "allow" };
    const entries = Object.entries(answers);
    if (entries.some(([, value]) => typeof value !== "string")) return { decision: "allow" };
    return { decision: "allow", answers: Object.fromEntries(entries) as Record<string, string> };
  }

  /** The agent's permission tool asks; the person answers on the screen. */
  async requestPermission(sessionId: string, token: string, tool: string, input: unknown): Promise<PermissionAnswer> {
    const session = this.#get(sessionId);
    if (!this.tokenMatches(sessionId, token)) throw new ChatRequestError(`the token does not belong to session ${sessionId}`);
    const requestId = randomUUID();
    const answer = new Promise<PermissionAnswer>((resolve) => session.pending.set(requestId, { resolve, input, tool }));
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

  async transcript(sessionId: string): Promise<string> {
    this.#get(sessionId);
    return (await this.#deps.store.readTranscript(sessionId)) ?? "";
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
        instructions: sessionInstructions(summary.purpose, folder?.name ?? null),
        env: this.#deps.environmentFor(summary.host),
      },
      {
        onEvent: (event) => {
          void this.#record(session, event).catch((error: unknown) =>
            this.#deps.logger.error({ err: error, session: summary.id }, "recording a chat event failed"),
          );
        },
        requestPermission: (ask) => this.#askPerson(session, ask),
        onHostSessionId: (id) => {
          if (session.stored.hostSessionId === id) return;
          session.stored = { ...session.stored, hostSessionId: id };
          void this.#deps.store.save(session.stored).catch((error: unknown) =>
            this.#deps.logger.error({ err: error, session: summary.id }, "saving the chat session failed"),
          );
        },
        onExit: (code, detail) => {
          session.process = undefined;
          for (const waiting of session.pending.values()) waiting.resolve({ behavior: "deny", message: "The agent stopped." });
          session.pending.clear();
          if (code !== 0 && code !== null) {
            this.#deps.logger.error({ session: summary.id, host: summary.host, code, detail }, "the chat agent exited with an error");
            void this.#record(session, { kind: "error", message: `${summary.host} stopped (exit ${code}): ${detail}` });
          }
          void this.#setState(session, SESSION_STATES.ended);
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
    const lines = transcriptLines(event, at);
    if (lines !== "") await this.#deps.store.appendTranscript(session.stored.summary.id, lines);
  }

  async #setState(session: LiveSession, state: SessionState): Promise<void> {
    if (session.stored.summary.state === state) return;
    session.stored = { ...session.stored, summary: { ...session.stored.summary, state } };
    this.#publish(session, { kind: "state", state }, this.#deps.now().toISOString());
    await this.#deps.store.save(session.stored);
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
