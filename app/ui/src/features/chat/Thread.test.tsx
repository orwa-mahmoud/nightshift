import { isAppPath } from "@shared/delegation/guidance";
import type { ChatEvent, KeptEvent, SessionDetail } from "@contracts/chat";
import { DEFAULT_VOICE } from "@contracts/settings";
import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router";
import { afterEach, describe, expect, it, vi } from "vitest";
import { agentOf, connectionOf, modelOf, overviewOf } from "../../../test/agents";
import { stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { ChatView } from "./ChatView";
import { threadOf } from "./chat-thread";
import { diffLines, filesFound } from "./tool-call";
import { Thread } from "./Thread";

const AT = "2026-12-13T02:00:00Z";
const kept = (seq: number, event: ChatEvent, turn = 1): KeptEvent => ({ seq, turn, at: AT, event });

/** One recorded turn: thinking, an edit, a command that failed, a search, a compaction, the reply, then a change of model. */
const TURN: readonly KeptEvent[] = [
  kept(1, { kind: "message", role: "user", text: "Fix the heading." }),
  kept(2, { kind: "thinking", text: "The heading lives in <b>the exporter</b>." }),
  kept(3, { kind: "message", role: "assistant", text: "I will fix the heading." }),
  kept(4, { kind: "tool-call", id: "t1", name: "Edit", input: { file_path: "src/export.ts", old_string: "const a = 1;\nTitel\nconst z = 9;", new_string: "const a = 1;\nTitle\nconst z = 9;" } }),
  kept(5, { kind: "tool-result", id: "t1", isError: false, text: "edited" }),
  kept(6, { kind: "tool-call", id: "t2", name: "Bash", input: { command: "npm test" } }),
  kept(7, { kind: "tool-result", id: "t2", isError: true, text: "1 failed" }),
  kept(8, { kind: "tool-call", id: "t3", name: "Grep", input: { pattern: "Titel" } }),
  kept(9, { kind: "tool-result", id: "t3", isError: false, text: "src/export.ts:4:Titel\nsrc/import.ts:9:Titel" }),
  kept(10, { kind: "compaction", summary: "" }),
  kept(11, { kind: "compaction", summary: "So far: the heading is fixed in one file." }),
  kept(14, { kind: "message", role: "assistant", text: "Both files are fixed." }),
  kept(15, { kind: "turn-end", isError: false, text: "" }),
  kept(16, { kind: "switch", what: "model", from: "", to: "opus" }),
];

const turnAt = (index: number): KeptEvent => {
  const found = TURN[index];
  if (found === undefined) throw new Error(`the recorded turn has no event ${String(index)}`);
  return found;
};

const order = (): string[] =>
  [...document.querySelectorAll('[data-testid="chat-person"], [data-testid="chat-thinking"], [data-testid="chat-agent-text"], [data-testid="tool-call"], [data-testid="chat-note"]')].map(
    (node) => node.getAttribute("data-kind") ?? node.getAttribute("data-note") ?? (node.getAttribute("data-testid") === "chat-thinking" ? "thinking" : node.getAttribute("data-testid") === "chat-person" ? "person" : "text"),
  );

/** Opens the line that folds a stretch's calls. */
const openTools = async (): Promise<void> => {
  const folded = await screen.findByTestId("tool-calls");
  const [line] = within(folded).getAllByRole("button");
  if (line === undefined) throw new Error("the calls have no line to open");
  fireEvent.click(line);
};

describe("a conversation as it happened", () => {
  afterEach(() => vi.unstubAllGlobals());

  it("draws an agent's answer as the Markdown it writes, its line breaks kept", async () => {
    const text = "The **Word tools** shift is unarmed.\nRun this:\n\n```sh\nns plan-exit\n```";
    renderWithProviders(<Thread items={threadOf([kept(1, { kind: "message", role: "user", text: "How do I close it?" }), kept(2, { kind: "message", role: "assistant", text }), kept(3, { kind: "turn-end", isError: false, text: "" })])} host="codex" showTools />);
    const answer = await screen.findByTestId("chat-agent-text");
    expect(within(answer).getByText("Word tools")).toBeInTheDocument();
    expect(answer.textContent).not.toContain("**");
    expect(answer.textContent).not.toContain("```");
    expect(within(answer).getByText("ns plan-exit").closest("pre, code")).not.toBeNull();
  });

  it("draws thinking, an edit, a command, a search, a compaction and a switch in order", async () => {
    renderWithProviders(<Thread items={threadOf(TURN)} host="claude" showTools />);
    await openTools();
    expect(order()).toEqual(["person", "thinking", "text", "edit", "command", "search", "compaction", "text", "switch"]);
    expect(screen.getAllByTestId("tool-call").map((call) => call.getAttribute("data-state"))).toEqual(["done", "failed", "done"]);
  });

  it("leaves the tools out, and nothing else, for a person who turned them off", async () => {
    renderWithProviders(<Thread items={threadOf(TURN)} host="claude" showTools={false} />);
    await screen.findByTestId("chat-person");
    expect(order()).toEqual(["person", "thinking", "text", "compaction", "text", "switch"]);
    expect(screen.queryByTestId("tool-calls")).toBeNull();
  });

  it("folds thinking as plain text, and a compaction's summary under its line", async () => {
    renderWithProviders(<Thread items={threadOf(TURN)} host="claude" showTools />);
    const thinking = await screen.findByTestId("chat-thinking");
    expect(thinking).not.toHaveAttribute("open");
    // The thought is shown as the characters it holds: nothing in it becomes markup.
    expect(thinking).toHaveTextContent("The heading lives in <b>the exporter</b>.");
    expect(thinking.querySelector("b")).toBeNull();
    const notes = screen.getAllByTestId("chat-note");
    expect(notes.map((note) => note.getAttribute("data-note"))).toEqual(["compaction", "switch"]);
    expect(notes[0]?.tagName).toBe("DETAILS");
    expect(notes[0]).toHaveTextContent("So far: the heading is fixed in one file.");
    expect(notes[1]).toHaveTextContent("Model changed from the default to opus.");
  });

  it("names the models a switch moved between as the picker does, an agent's variants as their one model", async () => {
    const cursor = agentOf("cursor", [], {
      connections: [connectionOf("sign-in", { models: [
        modelOf("composer-2.5", { label: "Composer 2.5" }),
        modelOf("gpt-5.5-high", { label: "GPT-5.5 1M High", carriedEffort: "high" }),
        modelOf("gpt-5.5-none", { label: "GPT-5.5 1M None", carriedEffort: "none" }),
      ] })],
    });
    stubFetch(({ url }) => {
      if (url === "/api/agents") return Response.json(overviewOf(["cursor"], { titles: { cursor: "Cursor" } }));
      if (url === "/api/agents/cursor") return Response.json(cursor);
      return new Response(null, { status: 404 });
    });
    const turn: KeptEvent[] = [kept(1, { kind: "switch", what: "model", from: "composer-2.5", to: "gpt-5.5-none" })];
    renderWithProviders(<Thread items={threadOf(turn)} host="cursor" showTools />);
    await waitFor(() => { expect(screen.getByTestId("chat-note")).toHaveTextContent("Model changed from Composer 2.5 to GPT-5.5 1M."); });
  });

  it("folds a stretch's calls into one line, then a line for each, then each with what it is: a diff, a command's output, a search's files", async () => {
    renderWithProviders(<Thread items={threadOf(TURN)} host="claude" showTools />);
    const folded = await screen.findByTestId("tool-calls");
    expect(folded).toHaveTextContent("3");
    expect(screen.queryByTestId("tool-call")).toBeNull();
    await openTools();
    const lines = screen.getAllByTestId("tool-call");
    expect(lines[0]).toHaveTextContent("Editsrc/export.ts");
    expect(lines[1]).toHaveTextContent("Bashnpm test");
    expect(within(lines[1] ?? document.body).getByTestId("tool-failed")).toBeInTheDocument();
    expect(screen.queryByTestId("tool-diff")).toBeNull();

    for (const line of lines) fireEvent.click(within(line).getByRole("button"));
    const signs = [...(await screen.findByTestId("tool-diff")).children].map((line) => `${line.getAttribute("data-sign") ?? ""}${line.textContent.slice(2)}`);
    expect(signs).toEqual([" const a = 1;", "-Titel", "+Title", " const z = 9;"]);
    expect(screen.getByTestId("tool-command")).toHaveTextContent("$ npm test");
    expect(screen.getAllByTestId("tool-output")[0]).toHaveTextContent("1 failed");
    expect(screen.getByTestId("tool-query")).toHaveTextContent("Searched for Titel");
    expect(screen.getByTestId("tool-files")).toHaveTextContent("src/export.tssrc/import.ts");
  });

  it("names the files a list of changes edits, with the lines of each", async () => {
    const changes = [
      { path: "src/new.ts", kind: { type: "add" }, diff: "const a = 1;\n" },
      { path: "src/export.ts", kind: { type: "update", move_path: null }, diff: "@@ -1,2 +1,2 @@\n const z = 9;\n-Titel\n+Title\n" },
    ];
    renderWithProviders(<Thread items={threadOf([kept(1, { kind: "tool-call", id: "t1", name: "file change", input: { changes } })])} host="codex" showTools />);
    const line = await screen.findByTestId("tool-call");
    expect(line).toHaveTextContent("File changesrc/new.ts, src/export.ts");
    fireEvent.click(within(line).getByRole("button"));
    const drawn = screen.getAllByTestId("tool-diff").map((diff) => [...diff.children].map((each) => each.textContent));
    expect(drawn).toEqual([["+ const a = 1;"], ["  @@ -1,2 +1,2 @@", "  const z = 9;", "- Titel", "+ Title"]]);
  });

  it("says what a search looks for, and where, also when it names its folder first", async () => {
    renderWithProviders(<Thread items={threadOf([kept(1, { kind: "tool-call", id: "t1", name: "Grep", input: { path: "src/chat", pattern: "Titel" } })])} host="claude" showTools />);
    const line = await screen.findByTestId("tool-call");
    expect(line).toHaveTextContent("GrepTitel");
    fireEvent.click(within(line).getByRole("button"));
    expect(screen.getByTestId("tool-query")).toHaveTextContent("Searched for Titel");
    expect(screen.getByTestId("call-fields")).toHaveTextContent("path src/chat");
  });

  it("shows a running call with its time, and a turn cut short with the reply as far as it got", async () => {
    const started = new Date(Date.now() - 65_000).toISOString();
    const running: KeptEvent[] = [
      { seq: 1, turn: 1, at: started, event: { kind: "message", role: "user", text: "Go." } },
      { seq: 2, turn: 1, at: started, event: { kind: "tool-call", id: "t1", name: "Bash", input: { command: "sleep 90" } } },
    ];
    const view = renderWithProviders(<Thread items={threadOf(running)} host="claude" showTools />);
    const shown = (await screen.findByTestId("tool-running")).textContent;
    expect(shown).toMatch(/^running 1:0[5-6]$/);
    // The time keeps counting while the call runs.
    await waitFor(() => { expect(screen.getByTestId("tool-running").textContent).not.toBe(shown); }, { timeout: 3000 });
    view.unmount();

    const cut = [kept(1, { kind: "message", role: "user", text: "Go." }), kept(2, { kind: "error", message: "claude stopped (exit 3): " }), kept(3, { kind: "interrupted", text: "Half an answ" })];
    renderWithProviders(<Thread items={threadOf(cut)} host="claude" showTools />);
    expect(await screen.findByTestId("chat-agent")).toHaveTextContent("Half an answ");
    expect(screen.getAllByTestId("chat-note").map((note) => note.getAttribute("data-note"))).toEqual(["error", "interrupted"]);
    expect(screen.getByText("The agent stopped before it finished this reply.")).toBeInTheDocument();
  });

  it("draws no command as running once its turn is over, and one that a message was sent into as running", () => {
    const call = (seq: number, id: string, turn = 1): KeptEvent => kept(seq, { kind: "tool-call", id, name: "Bash", input: { command: "sleep 90" } }, turn);
    const said = (seq: number, turn: number): KeptEvent => kept(seq, { kind: "message", role: "user", text: "Go." }, turn);
    const runningIn = (events: readonly KeptEvent[]): string[] =>
      threadOf(events).flatMap((item) => (item.kind === "agent" ? item.tools.filter((tool) => tool.running).map((tool) => tool.id) : []));
    const sentInto = [said(1, 1), call(2, "t1"), said(3, 2)];
    expect(runningIn(sentInto)).toEqual(["t1"]);
    const over: readonly ChatEvent[] = [{ kind: "interrupted", text: "" }, { kind: "turn-end", isError: false, text: "" }];
    for (const end of over) {
      const ended = [...sentInto, kept(4, end, 2)];
      expect(runningIn(ended)).toEqual([]);
      // The next turn's command runs again.
      expect(runningIn([...ended, said(5, 3), call(6, "t2", 3)])).toEqual(["t2"]);
    }
    renderWithProviders(<Thread items={threadOf([...sentInto, kept(4, { kind: "interrupted", text: "" }, 2)])} host="claude" showTools />);
    expect(screen.getByTestId("tool-call")).toHaveAttribute("data-state", "unknown");
    expect(screen.queryByTestId("tool-running")).toBeNull();
  });

  it("says how to sign the agent in when it refused the turn for that, in place of the agent's own error", async () => {
    stubFetch(({ url }) => Response.json(url === "/api/agents" ? overviewOf(["claude"]) : agentOf("claude", [], { signInCommand: "claude auth login" })));
    const refused = [
      kept(1, { kind: "message", role: "user", text: "Go." }),
      kept(2, { kind: "sign-in-needed" }),
      kept(3, { kind: "turn-end", isError: true, text: "Failed to authenticate: OAuth session expired" }),
    ];
    renderWithProviders(<MemoryRouter><Thread items={threadOf(refused)} host="claude" showTools /></MemoryRouter>);
    expect(await screen.findByRole("button", { name: "Sign in to claude" })).toBeInTheDocument();
    expect(screen.queryByText(/OAuth session expired/)).toBeNull();
    // A later failure of another kind is still told.
    const later = threadOf([...refused, kept(4, { kind: "message", role: "user", text: "Again." }, 2), kept(5, { kind: "turn-end", isError: true, text: "overloaded" }, 2)]);
    expect(later.at(-1)).toMatchObject({ note: "failed", text: "overloaded" });
  });

  it("links a reply's app paths to their pages, and leaves another origin's path as text", async () => {
    stubFetch(({ url }) => Response.json(url === "/api/agents" ? overviewOf(["claude"]) : agentOf("claude")));
    const followed: string[] = [];
    const items = threadOf([
      kept(1, { kind: "message", role: "user", text: "What runs?" }),
      kept(2, { kind: "message", role: "assistant", text: "One: [Word tools](/projects/p1/shifts/word-tools). Not [this](//evil.example/x)." }),
      kept(3, { kind: "turn-end", isError: false, text: "" }),
    ]);
    const links = { link: (href: string) => (isAppPath(href) ? { path: href, onFollow: () => { followed.push(href); } } : null) };
    renderWithProviders(<MemoryRouter><Thread items={items} host="claude" showTools links={links} /></MemoryRouter>);
    const link = await screen.findByRole("link", { name: "Word tools" });
    expect(link).toHaveAttribute("href", "/projects/p1/shifts/word-tools");
    await userEvent.click(link);
    expect(followed).toEqual(["/projects/p1/shifts/word-tools"]);
    expect(screen.queryByRole("link", { name: /this/ })).toBeNull();
  });

  it("names a file an agent points at by its words, never as a page of the app", async () => {
    stubFetch(({ url }) => Response.json(url === "/api/agents" ? overviewOf(["codex"]) : agentOf("codex")));
    const items = threadOf([
      kept(1, { kind: "message", role: "user", text: "Where?" }),
      kept(2, { kind: "message", role: "assistant", text: "In [notes/dusk.md](/work/tidepool/notes/dusk.md:3), by [the rule](/work/tidepool/rules.md)." }),
      kept(3, { kind: "turn-end", isError: false, text: "" }),
    ]);
    renderWithProviders(<MemoryRouter><Thread items={items} host="codex" showTools /></MemoryRouter>);
    expect(await screen.findByText("notes/dusk.md")).toHaveAttribute("title", "/work/tidepool/notes/dusk.md:3");
    expect(screen.getByText("/work/tidepool/rules.md")).toBeInTheDocument();
    expect(screen.queryByRole("link")).toBeNull();
  });

  it("says which folder to trust, and where, when the agent refused to work in it", async () => {
    stubFetch(({ url }) => Response.json(url === "/api/agents" ? overviewOf(["cursor"]) : agentOf("cursor")));
    const items = threadOf([
      kept(1, { kind: "message", role: "user", text: "Go." }),
      kept(2, { kind: "trust-needed", folder: "/work/app", command: 'cd "/work/app"\nagent' }),
      kept(3, { kind: "turn-end", isError: true, text: "" }),
    ]);
    renderWithProviders(<MemoryRouter><Thread items={items} host="cursor" showTools /></MemoryRouter>);
    expect(await screen.findByText(/^Cursor did not answer.*\/work\/app/i)).toBeInTheDocument();
    expect(screen.getByText(/^cd "\/work\/app"/)).toHaveTextContent("agent");
    expect(screen.getAllByTestId("chat-note")).toHaveLength(1);
  });

  it("shows what the person's message carried: an image the agent saw, and a record it was given by path", async () => {
    const turn = [
      kept(1, { kind: "message", role: "user", text: "Compare them." }),
      kept(2, {
        kind: "attachments",
        items: [
          { id: "at1", kind: "upload", name: "shot.png", mediaType: "image/png", bytes: 2048, path: "/conversations/s1/at1-shot.png", record: null, delivery: "image" },
          { id: "at2", kind: "record", name: "3-export.md", mediaType: "text/markdown", bytes: 900, path: ".nightshift/shifts/r1/receipts/3-export.md", record: "receipt", delivery: "path" },
        ],
      }),
      kept(3, { kind: "message", role: "assistant", text: "They match." }),
    ];
    renderWithProviders(<Thread items={threadOf(turn)} sessionId="s1" host="claude" showTools />);
    const person = await screen.findByTestId("chat-person");
    const [image, record] = within(person).getAllByTestId("attachment");
    expect(within(image ?? document.body).getByRole("img", { name: "shot.png" })).toHaveAttribute("src", "/api/chat/sessions/s1/attachments/at1");
    expect(record).toHaveTextContent("3-export.md");
    expect(within(record ?? document.body).getByTestId("attachment-status")).toHaveTextContent("By path");
    expect(within(screen.getByTestId("chat-agent")).queryByTestId("attachment")).toBeNull();
  });

  it("reads an edit's changed lines and a search's files", () => {
    expect(diffLines("", "new")).toEqual([{ sign: "+", text: "new" }]);
    expect(diffLines("a\nb", "a\nb")).toEqual([{ sign: " ", text: "a" }, { sign: " ", text: "b" }]);
    expect(filesFound("src/a.ts:3:x\n\nsrc/a.ts:9:y\ndocs/b.md")).toEqual(["src/a.ts", "docs/b.md"]);
    expect(filesFound("src/a.ts:3:x\nMakefile:9:y")).toEqual([]);
  });
});

/** A stand-in live stream the test speaks through. */
class SpokenEventSource extends EventTarget {
  static last: SpokenEventSource | null = null;
  readyState = 1;
  constructor() {
    super();
    SpokenEventSource.last = this;
  }
  close(): void {
    this.readyState = 2;
  }
}

describe("a conversation that loses its connection", () => {
  const quiet = window.EventSource;
  afterEach(() => {
    window.EventSource = quiet;
    SpokenEventSource.last = null;
    vi.unstubAllGlobals();
  });

  /** Opens a conversation `answer` tells of, and speaks through its live stream. */
  const open = async (answer: () => SessionDetail | Promise<SessionDetail>) => {
    window.EventSource = SpokenEventSource as unknown as typeof EventSource;
    stubFetch(async ({ url }) => {
      if (url === "/api/chat/sessions") return Response.json({ hosts: ["claude"], sessions: [SESSION] });
      if (url === "/api/agents") return Response.json(overviewOf(["claude"], { titles: { claude: "Claude Code" } }));
      if (url === "/api/settings") return Response.json({ settings: { voice: DEFAULT_VOICE, showToolCalls: true }, hasOwnBackground: false });
      return url === "/api/chat/sessions/s1" ? Response.json(await answer()) : new Response(null, { status: 404 });
    });
    renderWithProviders(
      <MemoryRouter>
        <ChatView sessionId="s1" place="page" />
      </MemoryRouter>,
    );
    await screen.findByText("Go on.");
    // The app asks the other tabs whether one keeps the stream before it opens its own.
    await waitFor(() => { expect(SpokenEventSource.last).not.toBeNull(); });
    return (seq: number, event: ChatEvent) => {
      act(() => { SpokenEventSource.last?.dispatchEvent(new MessageEvent("chat", { data: JSON.stringify({ type: "chat", sessionId: "s1", session: SESSION, turn: 1, at: AT, seq, event }) })); });
    };
  };
  const SESSION: SessionDetail["session"] = { id: "s1", host: "claude", connection: null, model: null, effort: null, purpose: "assistant", projectId: null, shiftId: null, title: "Go on", state: "working", askBefore: "writes", planMode: false, skills: [], createdAt: AT, character: { character: null, from: null } };
  const ASKED = kept(1, { kind: "message", role: "user", text: "Go on." });
  const START: SessionDetail = { session: SESSION, entries: [], pending: [], events: [ASKED], lastSeq: 1, turn: 1, partial: "", thinking: "", queue: { revision: 0, mode: "each", messages: [] } };

  it("catches up with a reply still being written after a break, however fast its pieces come", async () => {
    const answers: ((detail: SessionDetail) => void)[] = [];
    const say = await open(() => (screen.queryByText("Go on.") === null ? START : new Promise<SessionDetail>((resolve) => { answers.push(resolve); })));
    say(4, { kind: "text-delta", text: "three " });
    await waitFor(() => { expect(answers).toHaveLength(1); });
    say(5, { kind: "text-delta", text: "four " });
    say(6, { kind: "text-delta", text: "five" });
    answers[0]?.({ ...START, lastSeq: 4, partial: "one two three " });
    expect(await screen.findByText("one two three four five")).toBeInTheDocument();
    expect(answers).toHaveLength(1);
  });

  it("shows what follows once the app stopped in the middle of a reply and counts on from what it had kept", async () => {
    let detail = START;
    const say = await open(() => detail);
    for (let seq = 2; seq < 9; seq += 1) say(seq, { kind: "text-delta", text: "word " });
    detail = { ...START, events: [ASKED, kept(2, { kind: "message", role: "assistant", text: "All of it is done." })], lastSeq: 2 };
    act(() => { SpokenEventSource.last?.dispatchEvent(new Event("open")); });
    act(() => { SpokenEventSource.last?.dispatchEvent(new Event("open")); });
    expect(await screen.findByText("All of it is done.")).toBeInTheDocument();
    say(3, { kind: "message", role: "assistant", text: "And one thing more." });
    expect(await screen.findByText("And one thing more.")).toBeInTheDocument();
  });

  it("adds what follows on, drops what it has seen, and asks again after a gap or a break", async () => {
    window.EventSource = SpokenEventSource as unknown as typeof EventSource;
    const session: SessionDetail["session"] = { id: "s1", host: "claude", connection: null, model: null, effort: null, purpose: "assistant", projectId: null, shiftId: null, title: "Fix it", state: "working", askBefore: "writes", planMode: false, skills: [], createdAt: AT, character: { character: null, from: null } };
    const first = TURN.slice(0, 6);
    let detail: SessionDetail = { session, entries: [], pending: [], events: first, lastSeq: 6, turn: 1, partial: "", thinking: "", queue: { revision: 0, mode: "each", messages: [] } };
    let asked = 0;
    stubFetch(({ url }) => {
      if (url === "/api/chat/sessions") return Response.json({ hosts: ["claude"], sessions: [session] });
      if (url === "/api/agents") return Response.json(overviewOf(["claude"], { titles: { claude: "Claude Code" } }));
      if (url === "/api/settings") return Response.json({ settings: { voice: DEFAULT_VOICE, showToolCalls: true }, hasOwnBackground: false });
      if (url.startsWith("/api/agents/")) return new Response(null, { status: 404 });
      asked += 1;
      return Response.json(detail);
    });
    renderWithProviders(
      <MemoryRouter>
        <ChatView sessionId="s1" place="page" />
      </MemoryRouter>,
    );
    await openTools();
    expect(screen.getAllByTestId("tool-call")).toHaveLength(2);
    // The app asks the other tabs whether one keeps the stream before it opens its own.
    await waitFor(() => { expect(SpokenEventSource.last).not.toBeNull(); });
    const say = (event: KeptEvent | { seq: number; event: ChatEvent }) => {
      act(() => {
        SpokenEventSource.last?.dispatchEvent(new MessageEvent("chat", { data: JSON.stringify({ type: "chat", sessionId: "s1", session, turn: 1, at: AT, ...event }) }));
      });
    };
    const loads = asked;

    // The next event follows on, and the same one again changes nothing.
    say(turnAt(6));
    say(turnAt(6));
    expect(screen.getAllByTestId("tool-call")[1]).toHaveAttribute("data-state", "failed");
    say(turnAt(7));
    expect(screen.getAllByTestId("tool-call")).toHaveLength(3);
    expect(asked).toBe(loads);

    // Pieces of the reply arrive and show as it is written.
    say({ seq: 9, event: turnAt(8).event });
    say({ seq: 10, event: { kind: "text-delta", text: "Both fi" } });
    expect(screen.getAllByTestId("chat-agent").at(-1)).toHaveTextContent("Both fi");

    // The connection breaks; the rest of the turn happens unheard. When the stream opens again the
    // server is asked, and its answer shows everything once.
    detail = { ...detail, events: TURN, lastSeq: 16, session: { ...session, state: "idle" } };
    act(() => { SpokenEventSource.last?.dispatchEvent(new Event("open")); });
    act(() => { SpokenEventSource.last?.dispatchEvent(new Event("open")); });
    await waitFor(() => { expect(screen.getByText("Both files are fixed.")).toBeInTheDocument(); });
    expect(asked).toBeGreaterThan(loads);
    expect(screen.getAllByTestId("tool-call")).toHaveLength(3);
    expect(screen.getAllByText("Both files are fixed.")).toHaveLength(1);
    expect(screen.queryByText("Both fi")).toBeNull();

    // An event that skips a number is not guessed at: the server is asked again.
    const before = asked;
    say({ seq: 19, event: { kind: "message", role: "assistant", text: "Out of order." } });
    await waitFor(() => { expect(asked).toBeGreaterThan(before); });
    expect(screen.queryByText("Out of order.")).toBeNull();
  });
});
