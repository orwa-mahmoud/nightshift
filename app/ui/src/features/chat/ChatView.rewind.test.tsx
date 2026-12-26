import type { ChatEvent, KeptEvent, SessionDetail } from "@contracts/chat";
import { DEFAULT_VOICE } from "@contracts/settings";
import { composeMessage } from "@shared/chat/quoting";
import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { overviewOf } from "../../../test/agents";
import { stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { ChatView } from "./ChatView";
import { threadOf } from "./chat-thread";
import { Thread } from "./Thread";

const AT = "2026-12-13T02:00:00Z";
const kept = (seq: number, turn: number, event: ChatEvent): KeptEvent => ({ seq, turn, at: AT, event });

/** Four questions and their answers; the third answers the first reply. */
const TALK: readonly KeptEvent[] = [
  kept(1, 1, { kind: "message", role: "user", text: "First question." }),
  kept(2, 1, { kind: "message", role: "assistant", text: "First answer with details." }),
  kept(3, 1, { kind: "turn-end", isError: false, text: "" }),
  kept(4, 2, { kind: "message", role: "user", text: "Second question." }),
  kept(5, 2, { kind: "message", role: "assistant", text: "Second answer." }),
  kept(6, 2, { kind: "turn-end", isError: false, text: "" }),
  kept(7, 3, { kind: "message", role: "user", text: composeMessage({ reply: { seq: 2, excerpt: "First answer with details." }, quotes: [], body: "Third question." }) }),
  kept(8, 3, { kind: "message", role: "assistant", text: "Third answer." }),
  kept(9, 3, { kind: "turn-end", isError: false, text: "" }),
  kept(10, 4, { kind: "message", role: "user", text: "Fourth question." }),
  kept(11, 4, { kind: "message", role: "assistant", text: "Fourth answer." }),
  kept(12, 4, { kind: "turn-end", isError: false, text: "" }),
];

const SESSION: SessionDetail["session"] = { id: "s1", host: "claude", connection: null, model: null, effort: null, purpose: "assistant", projectId: null, shiftId: null, title: "Four questions", state: "idle", askBefore: "writes", planMode: false, skills: [], createdAt: AT, character: { character: null, from: null } };

let session: SessionDetail["session"];
let posts: { url: string; body: unknown }[];
/** How a message's send is answered, when a test decides when. */
let sendAnswer: Promise<Response> | null = null;

const start = (onStarted?: (sessionId: string) => void) =>
  renderWithProviders(
    <MemoryRouter>
      <ChatView sessionId="s1" place="page" {...(onStarted === undefined ? {} : { onStarted })} />
    </MemoryRouter>,
  );

/** The message that carries number `seq`. */
const message = (seq: number): HTMLElement => {
  const found = document.querySelector<HTMLElement>(`[data-seq="${String(seq)}"]`);
  if (found === null) throw new Error(`no message ${String(seq)} is shown`);
  return found;
};

/** Select `words` inside the message numbered `seq`, as dragging over them would. */
const select = (seq: number, words: string): void => {
  const walker = document.createTreeWalker(message(seq), NodeFilter.SHOW_TEXT);
  let node = walker.nextNode();
  while (node !== null && !(node.textContent ?? "").includes(words)) node = walker.nextNode();
  if (node === null) throw new Error(`message ${String(seq)} does not say ${words}`);
  const range = document.createRange();
  const from = (node.textContent ?? "").indexOf(words);
  range.setStart(node, from);
  range.setEnd(node, from + words.length);
  const selection = window.getSelection();
  selection?.removeAllRanges();
  selection?.addRange(range);
  fireEvent.mouseUp(message(seq));
};

describe("quoting, replying to and rewinding messages", () => {
  beforeEach(() => {
    session = SESSION;
    posts = [];
    sendAnswer = null;
    stubFetch(({ url, method, body }) => {
      if (method === "POST") {
        posts.push({ url, body });
        if (url.endsWith("/rewind")) return Response.json({ session: { ...SESSION, id: "s2", title: "Second question, asked better" }, how: "history" });
        return sendAnswer ?? Response.json({ accepted: true, queued: false }, { status: 202 });
      }
      if (url === "/api/chat/sessions") return Response.json({ hosts: ["claude"], sessions: [session] });
      if (url === "/api/agents") return Response.json(overviewOf(["claude"], { titles: { claude: "Claude Code" } }));
      if (url === "/api/settings") return Response.json({ settings: { voice: DEFAULT_VOICE, showToolCalls: true }, hasOwnBackground: false });
      if (url.startsWith("/api/agents/")) return new Response(null, { status: 404 });
      if (url === "/api/projects") return Response.json({ listPath: "/list", projects: [{ id: "p1", name: "harbor", path: "/work/harbor", state: "ready" }] });
      const detail: SessionDetail = { session, entries: [], pending: [], events: TALK, lastSeq: 12, turn: 4, partial: "", thinking: "", queue: { revision: 0, mode: "each", messages: [] } };
      return Response.json(detail);
    });
  });

  afterEach(() => {
    window.getSelection()?.removeAllRanges();
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
  });

  it("a quote reaches the agent as a quote, and each quote can be taken off before sending", async () => {
    start();
    await screen.findByText("Fourth answer.");
    // Nothing is selected, so no message offers a quote.
    expect(screen.queryByTestId("chat-quote")).toBeNull();

    select(2, "answer with details");
    await userEvent.click(within(message(2)).getByRole("button", { name: "Quote the selection" }));
    select(4, "Second");
    await userEvent.click(within(message(4)).getByRole("button", { name: "Quote the selection" }));
    const quotes = screen.getAllByTestId("chat-attached-quote");
    expect(quotes.map((quote) => quote.textContent)).toEqual(["Quoted: answer with details", "Quoted: Second"]);

    await userEvent.click(within(quotes[1] ?? document.body).getByRole("button", { name: "Remove this quote" }));
    expect(screen.getAllByTestId("chat-attached-quote")).toHaveLength(1);
    await userEvent.type(screen.getByRole("textbox", { name: "Write a message" }), "Which details?");
    await userEvent.click(screen.getByRole("button", { name: "Send" }));
    await waitFor(() => { expect(posts).toContainEqual({ url: "/api/chat/sessions/s1/messages", body: { text: "> answer with details\n\nWhich details?" } }); });
    // What was attached went with the message and is gone from the composer.
    await waitFor(() => { expect(screen.queryByTestId("chat-attached")).toBeNull(); });
  });

  it("keeps a quote taken while a message is on its way for the next message", async () => {
    let arrive: (answer: Response) => void = () => undefined;
    sendAnswer = new Promise((resolve) => { arrive = resolve; });
    start();
    await screen.findByText("Fourth answer.");
    select(2, "answer with details");
    await userEvent.click(within(message(2)).getByRole("button", { name: "Quote the selection" }));
    await userEvent.type(screen.getByRole("textbox", { name: "Write a message" }), "Which details?{Enter}");
    await waitFor(() => { expect(posts).toHaveLength(1); });
    select(4, "Second");
    await userEvent.click(within(message(4)).getByRole("button", { name: "Quote the selection" }));
    arrive(Response.json({ accepted: true, queued: false }, { status: 202 }));
    await waitFor(() => { expect(screen.getAllByTestId("chat-attached-quote").map((quote) => quote.textContent)).toEqual(["Quoted: Second"]); });
  });

  it("a reply names what it answers, and its link scrolls to that message and marks it", async () => {
    const scrolled = vi.spyOn(Element.prototype, "scrollIntoView");
    start();
    await screen.findByText("Fourth answer.");

    // The third message answers the first reply: it shows what it answers and its own words apart.
    const link = within(message(7)).getByTestId("chat-reply-link");
    expect(link).toHaveTextContent("In reply to: First answer with details.");
    expect(message(7)).toHaveTextContent("Third question.");
    expect(message(7)).not.toHaveTextContent("In reply to message 2");
    scrolled.mockClear();
    await userEvent.click(link);
    expect(scrolled.mock.instances).toContain(message(2));
    expect(message(2)).toHaveAttribute("data-highlighted", "true");
    expect(message(5)).toHaveAttribute("data-highlighted", "false");

    // Replying to a message puts a strip in the composer, where the person writes on at once, and the sent text opens with what it answers.
    await userEvent.click(within(message(5)).getByRole("button", { name: "Reply" }));
    expect(screen.getByTestId("chat-attached-reply")).toHaveTextContent("Replying to: Second answer.");
    await userEvent.keyboard("Are you sure?");
    await userEvent.click(screen.getByRole("button", { name: "Send" }));
    await waitFor(() => {
      expect(posts).toContainEqual({ url: "/api/chat/sessions/s1/messages", body: { text: "> In reply to message 5:\n> Second answer.\n\nAre you sure?" } });
    });
  });

  it("editing the second of four messages starts a new conversation from it and opens it", async () => {
    const opened: string[] = [];
    start((id) => opened.push(id));
    await screen.findByText("Fourth answer.");
    await userEvent.click(within(message(4)).getByRole("button", { name: "Edit" }));
    const editor = within(message(4)).getByRole("textbox", { name: "Your message, written again" });
    expect(editor).toHaveValue("Second question.");
    // The person is told what goes back and what does not, before anything is sent.
    expect(message(4)).toHaveTextContent("files, commits and what the agent already did stay as they are");
    await userEvent.clear(editor);
    await userEvent.type(editor, "Second question, asked better.");
    await userEvent.click(within(message(4)).getByRole("button", { name: "Send as a new conversation" }));
    await waitFor(() => { expect(posts).toEqual([{ url: "/api/chat/sessions/s1/rewind", body: { seq: 4, text: "Second question, asked better." } }]); });
    await waitFor(() => { expect(opened).toEqual(["s2"]); });
    // The conversation that was open still shows all four questions: nothing in it was changed.
    expect(screen.getAllByTestId("chat-person")).toHaveLength(4);
  });

  it("gives the focus back to Edit when an edit is cancelled from the keyboard", async () => {
    start();
    await screen.findByText("Fourth answer.");
    within(message(4)).getByRole("button", { name: "Edit" }).focus();
    await userEvent.keyboard("{Enter}");
    expect(within(message(4)).getByRole("textbox", { name: "Your message, written again" })).toHaveFocus();
    await userEvent.keyboard(" And why?");
    expect(within(message(4)).getByRole("textbox", { name: "Your message, written again" })).toHaveValue("Second question. And why?");
    within(message(4)).getByRole("button", { name: "Cancel" }).focus();
    await userEvent.keyboard("{Enter}");
    await waitFor(() => { expect(within(message(4)).getByRole("button", { name: "Edit" })).toHaveFocus(); });
  });

  it("offers no edit in a conversation with a shift's agent", async () => {
    session = { ...SESSION, purpose: "shift", projectId: "p1", shiftId: "night" };
    start();
    await screen.findByText("Fourth answer.");
    expect(within(message(4)).getByRole("button", { name: "Reply" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Edit" })).toBeNull();
  });

  it("says in the thread how a rewound conversation was carried on, and opens the earlier one", async () => {
    const opened: string[] = [];
    const carried = [kept(1, 1, { kind: "message", role: "user", text: "First question." }), kept(2, 1, { kind: "rewind", from: "s1", how: "fork" }), kept(3, 2, { kind: "host-turn", id: "turn-9" })];
    renderWithProviders(<Thread items={threadOf(carried)} host="codex" showTools onOpenSession={(id) => opened.push(id)} />);
    const note = await screen.findByTestId("chat-note");
    expect(note).toHaveAttribute("data-how", "fork");
    expect(note).toHaveTextContent("The agent forked its own conversation at that point.");
    await userEvent.click(within(note).getByRole("button", { name: "Open the earlier conversation" }));
    expect(opened).toEqual(["s1"]);
    // The host's own name for a turn is kept for a later rewind and shows as nothing.
    expect(screen.queryByText("turn-9")).toBeNull();
  });
});
