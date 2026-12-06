import { describe, expect, it } from "vitest";
import type { ChatHost } from "../../../contracts/chat.js";
import type { AppEvent } from "../../../contracts/events.js";
import { EventHub } from "../event-hub.js";
import { chosenAnswers, questionAsk } from "../../domain/chat/person-answer.js";
import { ChatService, ChatRequestError } from "./chat-service.js";
import type { ChatConnector, LaunchOptions, PersonAnswer, ProcessCallbacks, SessionStore, StoredSession } from "./ports.js";

const memoryStore = () => {
  const sessions = new Map<string, StoredSession>();
  const transcripts = new Map<string, string>();
  const store: SessionStore = {
    list: async () => [...sessions.values()],
    save: async (session) => void sessions.set(session.summary.id, session),
    appendTranscript: async (id, markdown) => void transcripts.set(id, (transcripts.get(id) ?? "") + markdown),
    readTranscript: async (id) => transcripts.get(id),
  };
  return { store, transcripts };
};

/** A connector that records each launch and lets the test drive the agent's side. */
const fakeConnector = (host: ChatHost = "claude") => {
  const launches: { options: LaunchOptions; callbacks: ProcessCallbacks; sent: string[] }[] = [];
  const connector: ChatConnector = {
    host,
    launch(options, callbacks) {
      const launch = { options, callbacks, sent: [] as string[] };
      launches.push(launch);
      return { send: (text) => void launch.sent.push(text), stop: async () => callbacks.onExit(0, "") };
    },
  };
  return { connector, launches };
};

const silent = { info: () => undefined, warn: () => undefined, error: () => undefined };
/** Idle stops the service has scheduled; a test runs them to stand for the time passing. */
const idleStops: (() => void)[] = [];

const service = (store: SessionStore, connector: ChatConnector | readonly ChatConnector[], events = new EventHub()) =>
  new ChatService({
    connectors: Array.isArray(connector) ? connector : [connector],
    store,
    events,
    logger: silent,
    now: () => new Date("2026-12-06T05:00:00Z"),
    folderFor: (projectId) => (projectId === null ? { path: "/home/ana", name: null } : projectId === "p1" ? { path: "/work/api", name: "api" } : undefined),
    mcpUrlFor: (id) => `http://127.0.0.1:4848/api/mcp/sessions/${id}`,
    environmentFor: () => ({ ANTHROPIC_API_KEY: "saved-key" }),
    idleStopMs: 600_000,
    setTimer: (callback) => {
      idleStops.push(callback);
      return () => {
        const at = idleStops.indexOf(callback);
        if (at >= 0) idleStops.splice(at, 1);
      };
    },
  });

describe("chat sessions", () => {
  it("starts an agent on the first message, in the project's folder, and keeps the transcript", async () => {
    const { store, transcripts } = memoryStore();
    const { connector, launches } = fakeConnector();
    const chat = service(store, connector);
    const session = await chat.start({ host: "claude", purpose: "review", projectId: "p1" });
    expect(launches).toHaveLength(0);
    await chat.send(session.id, "What changed overnight?");
    expect(launches[0]?.options).toMatchObject({ cwd: "/work/api", resumeHostSessionId: null });
    expect(launches[0]?.options.instructions).toMatch(/reviews a finished Nightshift run/);
    expect(launches[0]?.sent).toEqual(["What changed overnight?"]);
    launches[0]?.callbacks.onEvent({ kind: "message", role: "assistant", text: "Two items finished." });
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(transcripts.get(session.id)).toMatch(/## Person · .*\n\nWhat changed overnight\?/);
    expect(transcripts.get(session.id)).toMatch(/## Agent · .*\n\nTwo items finished\./);
  });

  it("refuses a project session without a project, and a project not in the list", async () => {
    const chat = service(memoryStore().store, fakeConnector().connector);
    await expect(chat.start({ host: "claude", purpose: "plan" })).rejects.toThrow(ChatRequestError);
    await expect(chat.start({ host: "claude", purpose: "plan", projectId: "nope" })).rejects.toThrow(/no project nope/);
  });

  it("puts each permission request to the person and gives the agent their answer", async () => {
    const events = new EventHub();
    const seen: AppEvent[] = [];
    events.subscribe((event) => seen.push(event));
    const { connector, launches } = fakeConnector();
    const chat = service(memoryStore().store, connector, events);
    const session = await chat.start({ host: "claude", purpose: "assistant" });
    await chat.send(session.id, "run the tests");
    const token = launches[0]?.options.mcp.token ?? "";
    const answer = chat.requestPermission(session.id, token, "Bash", { command: "npm test" });
    await new Promise((resolve) => setTimeout(resolve, 0));
    const request = seen.flatMap((event) => (event.type === "chat" && event.event.kind === "permission-request" ? [event.event] : []))[0];
    expect(request).toMatchObject({ tool: "Bash", input: { command: "npm test" } });
    await chat.answer(session.id, { requestId: request?.requestId ?? "", decision: "allow" });
    expect(await answer).toEqual({ behavior: "allow" });
  });

  it("turns a question into choices and returns the person's answers to the agent", async () => {
    const events = new EventHub();
    const seen: AppEvent[] = [];
    events.subscribe((event) => seen.push(event));
    const { connector, launches } = fakeConnector();
    const chat = service(memoryStore().store, connector, events);
    const session = await chat.start({ host: "claude", purpose: "assistant" });
    await chat.send(session.id, "help me plan");
    const input = { questions: [{ question: "Which branch?", options: [{ label: "main" }, { label: "dev" }] }] };
    const answer = chat.requestPermission(session.id, launches[0]?.options.mcp.token ?? "", "AskUserQuestion", input);
    await new Promise((resolve) => setTimeout(resolve, 0));
    const question = seen.flatMap((event) => (event.type === "chat" && event.event.kind === "question" ? [event.event] : []))[0];
    expect(question?.questions).toEqual([{ question: "Which branch?", options: ["main", "dev"] }]);
    await chat.answer(session.id, { requestId: question?.requestId ?? "", decision: "allow", answers: { "Which branch?": "dev" } });
    expect(await answer).toEqual({ behavior: "allow", updatedInput: { ...input, answers: { "Which branch?": "dev" } } });
  });

  it("refuses a permission request with another session's token", async () => {
    const { connector } = fakeConnector();
    const chat = service(memoryStore().store, connector);
    const session = await chat.start({ host: "claude", purpose: "assistant" });
    await expect(chat.requestPermission(session.id, "not-the-token", "Bash", {})).rejects.toThrow(/token does not belong/);
  });

  it("answers a question the agent raises on its own stream", async () => {
    const events = new EventHub();
    const seen: AppEvent[] = [];
    events.subscribe((event) => seen.push(event));
    let asked: Promise<PersonAnswer> | undefined;
    const connector: ChatConnector = {
      host: "codex",
      launch(_options, callbacks) {
        if (callbacks.askPerson === undefined) throw new Error("the connector was not given a way to ask");
        asked = callbacks.askPerson("command", { command: "ls" });
        return { send: () => undefined, stop: async () => undefined };
      },
    };
    const chat = service(memoryStore().store, connector, events);
    const session = await chat.start({ host: "codex", purpose: "assistant" });
    await chat.send(session.id, "look around");
    await new Promise((resolve) => setTimeout(resolve, 0));
    const request = seen.flatMap((event) => (event.type === "chat" && event.event.kind === "permission-request" ? [event.event] : []))[0];
    expect(request).toMatchObject({ tool: "command", input: { command: "ls" } });
    await chat.answer(session.id, { requestId: request?.requestId ?? "", decision: "allow" });
    expect(await asked).toEqual({ behavior: "allow" });
  });

  it("returns the person's chosen answer when the connector asks a question", async () => {
    const events = new EventHub();
    const seen: AppEvent[] = [];
    events.subscribe((event) => seen.push(event));
    let askPerson: ProcessCallbacks["askPerson"];
    const connector: ChatConnector = {
      host: "cursor",
      launch(_options, callbacks) {
        askPerson = callbacks.askPerson;
        return { send: () => undefined, stop: async () => undefined };
      },
    };
    const chat = service(memoryStore().store, connector, events);
    const session = await chat.start({ host: "cursor", purpose: "assistant" });
    await chat.send(session.id, "help me choose");
    if (askPerson === undefined) throw new Error("the connector was not given a way to ask");
    const ask = questionAsk([{ question: "Which file?", options: ["note.txt", "other.txt"] }]);
    const pending = askPerson(ask.tool, ask.input);
    await new Promise((resolve) => setTimeout(resolve, 0));
    const question = seen.flatMap((event) => (event.type === "chat" && event.event.kind === "question" ? [event.event] : []))[0];
    expect(question?.questions).toEqual([{ question: "Which file?", options: ["note.txt", "other.txt"] }]);
    await chat.answer(session.id, { requestId: question?.requestId ?? "", decision: "allow", answers: { "Which file?": "note.txt" } });
    expect(chosenAnswers(await pending)).toEqual({ "Which file?": "note.txt" });
  });

  it("resumes the host's own conversation after the app restarts", async () => {
    const { store } = memoryStore();
    const first = fakeConnector();
    const before = service(store, first.connector);
    const session = await before.start({ host: "claude", purpose: "assistant" });
    await before.send(session.id, "remember the number 7");
    first.launches[0]?.callbacks.onHostSessionId("host-abc");
    await new Promise((resolve) => setTimeout(resolve, 0));
    await before.stopAll();

    const second = fakeConnector();
    const after = service(store, second.connector);
    await after.load();
    expect(after.list().map((summary) => [summary.id, summary.state])).toEqual([[session.id, "ended"]]);
    await after.send(session.id, "what was the number?");
    expect(second.launches[0]?.options.resumeHostSessionId).toBe("host-abc");
  });

  it("moves a conversation to another host, which is handed what was said, and keeps one transcript", async () => {
    const { store, transcripts } = memoryStore();
    const claude = fakeConnector("claude");
    const codex = fakeConnector("codex");
    const chat = service(store, [claude.connector, codex.connector]);
    const session = await chat.start({ host: "claude", model: "opus", purpose: "assistant" });
    await chat.send(session.id, "Which runs ended last night?");
    claude.launches[0]?.callbacks.onHostSessionId("claude-thread");
    claude.launches[0]?.callbacks.onEvent({ kind: "message", role: "assistant", text: "Two runs:\n- tidy-logs\n- export-notes" });
    await new Promise((resolve) => setTimeout(resolve, 0));

    const moved = await chat.change(session.id, { host: "codex" });
    expect(moved).toMatchObject({ host: "codex", model: null, state: "idle" });
    await chat.send(session.id, "And which one had a snag?");
    expect(codex.launches[0]?.options.resumeHostSessionId).toBeNull();
    expect(codex.launches[0]?.options.instructions).toMatch(/started earlier, before you joined it/);
    expect(codex.launches[0]?.options.instructions).toContain("- tidy-logs");
    expect(codex.launches[0]?.options.instructions).not.toContain("And which one had a snag?");

    const detail = await chat.detail(session.id);
    expect(detail.entries.map((entry) => (entry.kind === "message" ? `${entry.role}: ${entry.text}` : `note: ${entry.text}`))).toEqual([
      "person: Which runs ended last night?",
      "agent: Two runs:\n- tidy-logs\n- export-notes",
      "note: moved from claude to codex",
      "person: And which one had a snag?",
    ]);
    expect(transcripts.get(session.id)).toContain("_Moved from claude to codex");
  });

  it("keeps the host's own conversation when only the model changes", async () => {
    const { store } = memoryStore();
    const { connector, launches } = fakeConnector();
    const chat = service(store, connector);
    const session = await chat.start({ host: "claude", purpose: "assistant" });
    await chat.send(session.id, "Hello");
    launches[0]?.callbacks.onHostSessionId("claude-thread");
    await chat.change(session.id, { model: "haiku" });
    await chat.send(session.id, "Again");
    expect(launches[1]?.options).toMatchObject({ model: "haiku", resumeHostSessionId: "claude-thread" });
    expect(launches[1]?.options.instructions).not.toMatch(/started earlier/);
  });

  it("shows a question the agent is waiting on when the session is opened again", async () => {
    const { store } = memoryStore();
    const { connector, launches } = fakeConnector();
    const chat = service(store, connector);
    const session = await chat.start({ host: "claude", purpose: "assistant" });
    await chat.send(session.id, "Help me pick");
    const ask = questionAsk([{ question: "Which plan?", options: ["Label the folders", "Retry a failed export"] }]);
    void launches[0]?.callbacks.askPerson?.(ask.tool, ask.input);
    await new Promise((resolve) => setTimeout(resolve, 0));
    const detail = await chat.detail(session.id);
    expect(detail.pending).toEqual([
      expect.objectContaining({ tool: ask.tool, questions: [{ question: "Which plan?", options: ["Label the folders", "Retry a failed export"] }] }),
    ]);
  });

  it("names a conversation from its first message, keeping its project in front", async () => {
    const { store } = memoryStore();
    const { connector } = fakeConnector();
    const chat = service(store, connector);
    const assistant = await chat.start({ host: "claude", purpose: "assistant" });
    await chat.send(assistant.id, "Show me the open decisions and filter them to the harbor project, then open the oldest one");
    await chat.send(assistant.id, "Thanks");
    expect(chat.session(assistant.id).title).toBe("Show me the open decisions and filter them to the harbor pr…");
    const review = await chat.start({ host: "claude", purpose: "review", projectId: "p1" });
    expect(review.title).toBe("review · api");
    await chat.send(review.id, "What changed overnight?");
    expect(chat.session(review.id).title).toBe("api: What changed overnight?");
  });

  it("closes an ask the agent stopped waiting for, so no stale card stays", async () => {
    const { store } = memoryStore();
    const { connector, launches } = fakeConnector();
    const events = new EventHub();
    const seen: AppEvent[] = [];
    events.subscribe((event) => seen.push(event));
    const chat = service(store, connector, events);
    const session = await chat.start({ host: "claude", purpose: "assistant" });
    await chat.send(session.id, "Write a note");
    const stopped = new AbortController();
    const answer = chat.requestPermission(session.id, launches[0]?.options.mcp.token ?? "", "Write", { file_path: "note.txt" }, stopped.signal);
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect((await chat.detail(session.id)).pending).toHaveLength(1);
    stopped.abort();
    expect(await answer).toEqual({ behavior: "deny", message: "The agent stopped waiting for an answer." });
    expect((await chat.detail(session.id)).pending).toEqual([]);
    expect(seen.some((event) => event.type === "chat" && event.event.kind === "ask-closed")).toBe(true);
  });

  it("ends an idle agent's process and resumes its conversation on the next message", async () => {
    idleStops.length = 0;
    const { store } = memoryStore();
    const { connector, launches } = fakeConnector();
    const chat = service(store, connector);
    const session = await chat.start({ host: "claude", purpose: "assistant" });
    await chat.send(session.id, "Hello");
    launches[0]?.callbacks.onHostSessionId("claude-thread");
    launches[0]?.callbacks.onEvent({ kind: "state", state: "idle" });
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(idleStops).toHaveLength(1);
    idleStops[0]?.();
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(chat.session(session.id).state).toBe("idle");
    await chat.send(session.id, "Again");
    expect(launches).toHaveLength(2);
    expect(launches[1]?.options.resumeHostSessionId).toBe("claude-thread");
  });
});
