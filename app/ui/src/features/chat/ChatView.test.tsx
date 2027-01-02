import type { SessionDetail } from "@contracts/chat";
import { DEFAULT_VOICE } from "@contracts/settings";
import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { renderWithProviders } from "../../../test/render";
import { agentOf, connectionOf, modelOf, overviewOf } from "../../../test/agents";
import { stubFetch } from "../../../test/fetch-stub";
import { ChatView } from "./ChatView";

const DETAIL: SessionDetail = {
  session: { id: "s1", host: "claude", connection: null, model: null, effort: null, purpose: "assistant", projectId: null, shiftId: null, title: "Which shifts ended?", state: "working", askBefore: "writes", skills: [], createdAt: "2026-12-06T05:00:00Z", character: { character: null, from: null } },
  entries: [
    { kind: "message", role: "person", host: null, at: "2026-12-06T05:00:00Z", text: "Which shifts ended?" },
    { kind: "message", role: "agent", host: "codex", at: "2026-12-06T05:00:05Z", text: "Two shifts ended." },
    { kind: "note", at: "2026-12-06T05:01:00Z", text: "moved from codex to claude" },
  ],
  pending: [{ requestId: "r1", tool: "Write", input: { file_path: "note.txt" }, questions: null }],
  // A conversation from before events were kept: its transcript is all it has.
  events: [],
  lastSeq: 0,
  turn: 0,
  partial: "",
  thinking: "",
  queue: { revision: 0, mode: "each", messages: [] },
};

const OVERVIEW = overviewOf(["claude", "codex"], { titles: { claude: "Claude Code", codex: "Codex" } });

const CLAUDE = agentOf("claude", ["opus", "fable[1m]"], {
  title: "Claude Code",
  connections: [
    connectionOf("sign-in", { provider: "Anthropic", models: [modelOf("opus", { efforts: ["low", "high"] }), modelOf("fable[1m]", { efforts: ["low"] })] }),
    connectionOf("work", { label: "Work", keyVariable: "WORK_TOKEN", hasKey: true, origin: "configured", models: [modelOf("bedrock-only")] }),
  ],
});

let calls: { method: string; url: string; body: unknown }[];
let failSend = false;
/** What the server holds of the conversation; null when it holds none. */
let shown: SessionDetail | null = DETAIL;
/** How a message's send is answered, when a test decides when. */
let sendAnswer: Promise<Response> | null = null;

const json = (body: unknown, status = 200) => new Response(JSON.stringify(body), { status });

const start = () =>
  renderWithProviders(
    <MemoryRouter>
      <ChatView sessionId="s1" place="page" />
    </MemoryRouter>,
  );

describe("a conversation", () => {
  beforeEach(() => {
    calls = [];
    failSend = false;
    shown = DETAIL;
    sendAnswer = null;
    stubFetch(({ url, method, body }) => {
      if (method !== "GET") {
        calls.push({ method, url, body });
        if (failSend && url.endsWith("/messages")) return json({ error: "invalid-request" }, 400);
        if (sendAnswer !== null && url.endsWith("/messages")) return sendAnswer;
        return method === "PATCH" ? json({ ...DETAIL.session, host: "codex" }) : new Response(null, { status: 204 });
      }
      if (url === "/api/chat/sessions") return json({ hosts: ["claude", "codex"], sessions: [DETAIL.session] });
      if (url === "/api/agents") return json(OVERVIEW);
      if (url === "/api/agents/claude") return json(CLAUDE);
      if (url === "/api/agents/codex") return json({ ...CLAUDE, host: "codex", title: "Codex" });
      if (url === "/api/settings") return json({ settings: { voice: DEFAULT_VOICE }, hasOwnBackground: false });
      return shown === null ? json({ error: "not-found" }, 404) : json(shown);
    });
  });

  afterEach(() => vi.unstubAllGlobals());

  it("shows each reply under the agent that wrote it, and the move between agents", async () => {
    start();
    expect(await screen.findByText("Two shifts ended.")).toBeInTheDocument();
    expect(screen.getByText(/^Codex ·/)).toBeInTheDocument();
    expect(screen.getByTestId("chat-note")).toHaveTextContent("moved from codex to claude");
  });

  it("answers a waiting permission in place", async () => {
    start();
    await userEvent.click(await screen.findByRole("button", { name: "Allow" }));
    await waitFor(() => { expect(calls).toEqual([{ method: "POST", url: "/api/chat/sessions/s1/answers", body: { requestId: "r1", decision: "allow" } }]); });
  });

  it("takes the person's own words for a question that offers no answers", async () => {
    const question = "What should it be called?";
    shown = { ...DETAIL, pending: [{ requestId: "r2", tool: "AskUserQuestion", input: {}, questions: [{ question, options: [], other: true }] }] };
    start();
    const answer = await screen.findByRole("button", { name: "Answer" });
    expect(answer).toBeDisabled();
    await userEvent.type(screen.getByRole("textbox", { name: question }), "Harbor");
    await userEvent.click(answer);
    await waitFor(() => { expect(calls).toEqual([{ method: "POST", url: "/api/chat/sessions/s1/answers", body: { requestId: "r2", decision: "allow", answers: { [question]: "Harbor" } } }]); });
  });

  it("answers a question in the person's own words beside its choices, only where the agent takes them", async () => {
    const way = "Which way?";
    const size = "Which size?";
    shown = {
      ...DETAIL,
      pending: [{ requestId: "r3", tool: "AskUserQuestion", input: {}, questions: [{ question: way, options: ["Left", "Right"], other: true }, { question: size, options: ["Small", "Large"], other: false }] }],
    };
    start();
    const first = within(await screen.findByRole("radiogroup", { name: way }));
    const second = within(screen.getByRole("radiogroup", { name: size }));
    expect(second.queryByRole("radio", { name: "Something else" })).toBeNull();
    await userEvent.click(second.getByRole("radio", { name: "Small" }));
    await userEvent.click(first.getByRole("radio", { name: "Something else" }));
    // Nothing is written yet, so there is no answer to send.
    const answer = screen.getByRole("button", { name: "Answer" });
    expect(answer).toBeDisabled();
    await userEvent.type(screen.getByRole("textbox", { name: "Write your answer" }), "Straight on");
    await userEvent.click(answer);
    await waitFor(() => { expect(calls).toEqual([{ method: "POST", url: "/api/chat/sessions/s1/answers", body: { requestId: "r3", decision: "allow", answers: { [way]: "Straight on", [size]: "Small" } } }]); });
  });

  it("shows what an agent asks to write by its lines, and a command with the folder it runs in", async () => {
    shown = { ...DETAIL, pending: [{ requestId: "r4", tool: "Edit", input: { file_path: "note.txt", old_string: "one\ntwo", new_string: "one\nthree", replace_all: true }, questions: null }] };
    const { unmount } = start();
    const lines = within(await screen.findByTestId("tool-diff"));
    expect(lines.getByText(/two/)).toHaveAttribute("data-sign", "-");
    expect(lines.getByText(/three/)).toHaveAttribute("data-sign", "+");
    expect(screen.getByTestId("call-fields")).toHaveTextContent("replace all true");
    unmount();
    shown = { ...DETAIL, pending: [{ requestId: "r5", tool: "command", input: { command: "ls notes", cwd: "/work/tidepool" }, questions: null }] };
    start();
    expect(await screen.findByText("ls notes")).toBeInTheDocument();
    expect(screen.getByTestId("call-fields")).toHaveTextContent("Runs in /work/tidepool");
    expect(screen.queryByTestId("ask-reason")).toBeNull();
  });

  it("names the agent's own setting behind a request, and the file it is changed in", async () => {
    const reason = { settings: [{ name: "approval_policy", value: "on-request", full: "never" }], file: "/home/me/.codex/config.toml" };
    shown = { ...DETAIL, pending: [{ requestId: "r6", tool: "command", input: { command: "rg council" }, questions: null, reason }] };
    start();
    const why = await screen.findByTestId("ask-reason");
    expect(why).toHaveTextContent("/home/me/.codex/config.toml");
    expect(why).toHaveTextContent('approval_policy = "never"');
    expect(why).toHaveTextContent("on-request");
  });

  it("says when the conversation is gone, and leaves nothing to write to it", async () => {
    shown = null;
    start();
    expect(await screen.findByText(/is not in the app any more/)).toBeInTheDocument();
    expect(screen.queryByRole("textbox", { name: "Write a message" })).toBeNull();
  });

  it("says when the conversation on screen was deleted elsewhere, and keeps what was said and typed", async () => {
    start();
    const box = await screen.findByLabelText("Write a message");
    await userEvent.type(box, "first{Enter}");
    shown = null;
    await userEvent.type(box, "second{Enter}and a third");
    expect(await screen.findByTestId("chat-blocked")).toHaveTextContent(/is not in the app any more/);
    expect(screen.getByText("Two shifts ended.")).toBeInTheDocument();
    expect(box).toHaveValue("and a third");
    await userEvent.type(box, "{Enter}");
    expect(calls.filter(({ url }) => url.endsWith("/messages"))).toHaveLength(2);
  });

  it("sends a message once however often Enter is pressed, and keeps what is typed meanwhile", async () => {
    let arrive: (answer: Response) => void = () => undefined;
    sendAnswer = new Promise((resolve) => { arrive = resolve; });
    start();
    const box = await screen.findByLabelText("Write a message");
    await userEvent.type(box, "hello{Enter}{Enter}");
    await userEvent.type(box, " and then");
    arrive(new Response(null, { status: 204 }));
    await waitFor(() => { expect(box).toHaveValue("and then"); });
    expect(calls.filter(({ url }) => url.endsWith("/messages"))).toHaveLength(1);
  });

  it("sends nothing on the Enter that ends a word being composed, also as Safari reports it", async () => {
    start();
    const box = await screen.findByLabelText("Write a message");
    await userEvent.type(box, "日本");
    fireEvent.keyDown(box, { key: "Enter", keyCode: 229, isComposing: false });
    fireEvent.keyDown(box, { key: "Enter", isComposing: true });
    await userEvent.type(box, "語");
    fireEvent.keyDown(box, { key: "Enter", keyCode: 13 });
    await waitFor(() => { expect(calls).toEqual([{ method: "POST", url: "/api/chat/sessions/s1/messages", body: { text: "日本語" } }]); });
  });

  it("keeps the typed text when a message cannot be sent", async () => {
    failSend = true;
    start();
    const box = await screen.findByLabelText("Write a message");
    await userEvent.type(box, "Open the decisions{Enter}");
    expect(await screen.findByText("That request is missing something or has a value the app does not accept.")).toBeInTheDocument();
    expect(box).toHaveValue("Open the decisions");
  });

  it("moves the conversation to another agent from the picker", async () => {
    start();
    await screen.findByText("Two shifts ended.");
    await userEvent.click(screen.getByTestId("chat-seat"));
    const [picker] = await screen.findAllByLabelText("Agent");
    if (picker === undefined) throw new Error("the agent picker is missing");
    await userEvent.click(picker);
    await userEvent.click(await screen.findByRole("option", { name: "Codex" }));
    await waitFor(() => { expect(calls).toContainEqual({ method: "PATCH", url: "/api/chat/sessions/s1", body: { host: "codex" } }); });
  });

  it("lists the agent's models and starts a new conversation on the model and effort chosen", async () => {
    renderWithProviders(
      <MemoryRouter>
        <ChatView sessionId={null} place="page" />
      </MemoryRouter>,
    );
    await userEvent.click(await screen.findByTestId("chat-seat"));
    const pick = async (label: string, option: string) => {
      const [picker] = await screen.findAllByLabelText(label);
      if (picker === undefined) throw new Error(`the ${label} picker is missing`);
      await userEvent.click(picker);
      await userEvent.click(await screen.findByRole("option", { name: option }));
    };
    await pick("Model", "fable · 1M");
    await pick("Model", "opus");
    await pick("Effort", "high");
    await userEvent.type(await screen.findByLabelText("Write a message"), "hello{Enter}");
    await waitFor(() => { expect(calls[0]).toEqual({ method: "POST", url: "/api/chat/sessions", body: { host: "claude", purpose: "assistant", model: "opus", effort: "high" } }); });
  });

  it("drops the effort when the next model does not take it", async () => {
    shown = { ...DETAIL, session: { ...DETAIL.session, state: "idle", model: "opus", effort: "high" }, pending: [] };
    start();
    await screen.findByText("Two shifts ended.");
    await userEvent.click(screen.getByTestId("chat-seat"));
    const [picker] = await screen.findAllByLabelText("Model");
    if (picker === undefined) throw new Error("the model picker is missing");
    await userEvent.click(picker);
    await userEvent.click(await screen.findByRole("option", { name: "fable · 1M" }));
    await waitFor(() => { expect(calls).toContainEqual({ method: "PATCH", url: "/api/chat/sessions/s1", body: { model: "fable[1m]", effort: null } }); });
  });
});

describe("a conversation begun before the agents have answered", () => {
  afterEach(() => vi.unstubAllGlobals());

  it("starts on the agent spoken with last, not on the first one listed", async () => {
    const started: unknown[] = [];
    let answer = (): void => undefined;
    const answered = new Promise<void>((resolve) => { answer = resolve; });
    stubFetch(async ({ url, method, body }) => {
      if (method === "POST" && url === "/api/chat/sessions") {
        started.push(body);
        return json({ ...DETAIL.session, id: "s9", host: "codex" });
      }
      if (method !== "GET") return new Response(null, { status: 204 });
      if (url === "/api/chat/sessions") return json({ hosts: ["claude", "codex"], sessions: [{ ...DETAIL.session, host: "codex", model: "gpt-large" }] });
      if (url === "/api/agents") return json(OVERVIEW);
      if (url.startsWith("/api/agents/")) {
        await answered;
        return json(url.endsWith("/codex") ? agentOf("codex", ["gpt-large"]) : CLAUDE);
      }
      if (url === "/api/settings") return json({ settings: { voice: DEFAULT_VOICE, showToolCalls: true }, hasOwnBackground: false });
      return json(DETAIL);
    });
    renderWithProviders(
      <MemoryRouter>
        <ChatView sessionId={null} place="panel" />
      </MemoryRouter>,
    );
    await userEvent.type(await screen.findByRole("textbox", { name: "Write a message" }), "Hello{Enter}");
    answer();
    await waitFor(() => { expect(started).toHaveLength(1); });
    expect(started[0]).toMatchObject({ host: "codex", model: "gpt-large" });
  });
});

describe("a session about a shift", () => {
  afterEach(() => vi.unstubAllGlobals());

  it("asks which shift when several are going, and starts bound to the one picked", async () => {
    const started: unknown[] = [];
    const shift = (id: string, title: string) => ({ id, title, role: "coordinator", archive: null, state: "armed" });
    stubFetch(({ url, method, body }) => {
      if (method === "POST" && url === "/api/chat/sessions") {
        started.push(body);
        return json({ ...DETAIL.session, id: "s9", purpose: "shift", projectId: "p1", shiftId: (body as { shiftId: string }).shiftId });
      }
      if (method !== "GET") return new Response(null, { status: 204 });
      if (url === "/api/chat/sessions") return json({ hosts: ["claude"], sessions: [] });
      if (url === "/api/agents") return json(OVERVIEW);
      if (url === "/api/agents/claude") return json(CLAUDE);
      if (url === "/api/agents/codex") return json(agentOf("codex"));
      if (url === "/api/settings") return json({ settings: { voice: DEFAULT_VOICE, showToolCalls: true }, hasOwnBackground: false });
      if (url === "/api/projects") return json({ projects: [{ id: "p1", name: "harbor", path: "/work/harbor", state: "ready" }] });
      if (url === "/api/projects/p1/shifts") return json({ shifts: [shift("export-notes", "Export notes"), shift("tidy-logs", "Tidy logs"), { ...shift("old", "Old"), state: "ended" }, { ...shift("by-hand", "Closed by hand"), state: "not-armed", open: 0, ticked: 3 }] });
      return json(DETAIL);
    });
    renderWithProviders(
      <MemoryRouter>
        <ChatView sessionId={null} place="panel" purpose="shift" projectId="p1" />
      </MemoryRouter>,
    );
    const user = userEvent.setup();
    await user.type(await screen.findByRole("textbox", { name: "Write a message" }), "How is it going?");
    // A project alone does not say which run: nothing is sent until one is picked.
    await screen.findByTestId("chat-shift-pick");
    expect(screen.getByRole("button", { name: "Send" })).toBeDisabled();
    await user.click(screen.getByRole("combobox", { name: "Which shift is this about?" }));
    await user.click(await screen.findByRole("option", { name: "Tidy logs" }));
    for (const over of ["Old", "Closed by hand"]) expect(screen.queryByRole("option", { name: over })).toBeNull();
    await user.click(screen.getByRole("button", { name: "Send" }));
    await waitFor(() => { expect(started).toHaveLength(1); });
    expect(started[0]).toMatchObject({ purpose: "shift", projectId: "p1", shiftId: "tidy-logs" });
  });
});
