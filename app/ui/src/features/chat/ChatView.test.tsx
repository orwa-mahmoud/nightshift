import type { SessionDetail } from "@contracts/chat";
import { DEFAULT_VOICE } from "@contracts/settings";
import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { renderWithProviders } from "../../../test/render";
import { agentOf, connectionOf, modelOf, overviewOf } from "../../../test/agents";
import { stubFetch } from "../../../test/fetch-stub";
import { ChatView } from "./ChatView";

const DETAIL: SessionDetail = {
  session: { id: "s1", host: "claude", connection: null, model: null, effort: null, purpose: "assistant", projectId: null, runId: null, title: "Which runs ended?", state: "working", createdAt: "2026-12-06T05:00:00Z", character: { character: null, from: null } },
  entries: [
    { kind: "message", role: "person", host: null, at: "2026-12-06T05:00:00Z", text: "Which runs ended?" },
    { kind: "message", role: "agent", host: "codex", at: "2026-12-06T05:00:05Z", text: "Two runs ended." },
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
    connectionOf("sign-in", { provider: "Anthropic", models: [modelOf("opus", { efforts: ["low", "high"] }), modelOf("fable[1m]")] }),
    connectionOf("work", { label: "Work", keyVariable: "WORK_TOKEN", hasKey: true, origin: "configured", models: [modelOf("bedrock-only")] }),
  ],
});

let calls: { method: string; url: string; body: unknown }[];
let failSend = false;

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
    stubFetch(({ url, method, body }) => {
      if (method !== "GET") {
        calls.push({ method, url, body });
        if (failSend && url.endsWith("/messages")) return json({ error: "invalid-request" }, 400);
        return method === "PATCH" ? json({ ...DETAIL.session, host: "codex" }) : new Response(null, { status: 204 });
      }
      if (url === "/api/chat/sessions") return json({ hosts: ["claude", "codex"], sessions: [DETAIL.session] });
      if (url === "/api/agents") return json(OVERVIEW);
      if (url === "/api/agents/claude") return json(CLAUDE);
      if (url === "/api/agents/codex") return json({ ...CLAUDE, host: "codex", title: "Codex" });
      if (url === "/api/settings") return json({ settings: { voice: DEFAULT_VOICE }, hasOwnBackground: false });
      return json(DETAIL);
    });
  });

  afterEach(() => vi.unstubAllGlobals());

  it("shows each reply under the agent that wrote it, and the move between agents", async () => {
    start();
    expect(await screen.findByText("Two runs ended.")).toBeInTheDocument();
    expect(screen.getByText(/^codex ·/)).toBeInTheDocument();
    expect(screen.getByTestId("chat-note")).toHaveTextContent("moved from codex to claude");
  });

  it("answers a waiting permission in place", async () => {
    start();
    await userEvent.click(await screen.findByRole("button", { name: "Allow" }));
    await waitFor(() => { expect(calls).toEqual([{ method: "POST", url: "/api/chat/sessions/s1/answers", body: { requestId: "r1", decision: "allow" } }]); });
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
    await screen.findByText("Two runs ended.");
    const [picker] = screen.getAllByLabelText("Agent");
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
    const pick = async (label: string, option: string) => {
      const [picker] = await screen.findAllByLabelText(label);
      if (picker === undefined) throw new Error(`the ${label} picker is missing`);
      await userEvent.click(picker);
      await userEvent.click(await screen.findByRole("option", { name: option }));
    };
    await pick("Model", "fable[1m]");
    await pick("Model", "opus");
    await pick("Effort", "high");
    await userEvent.type(await screen.findByLabelText("Write a message"), "hello{Enter}");
    await waitFor(() => { expect(calls[0]).toEqual({ method: "POST", url: "/api/chat/sessions", body: { host: "claude", purpose: "assistant", model: "opus", effort: "high" } }); });
  });

  it("offers another connection's own models, and moves a running conversation to it", async () => {
    start();
    await screen.findByText("Two runs ended.");
    const [picker] = await screen.findAllByLabelText("Connection");
    if (picker === undefined) throw new Error("the connection picker is missing");
    await userEvent.click(picker);
    await userEvent.click(await screen.findByRole("option", { name: "Work" }));
    await waitFor(() => { expect(calls).toContainEqual({ method: "PATCH", url: "/api/chat/sessions/s1", body: { connection: "work" } }); });
  });
});

describe("a session about a run", () => {
  afterEach(() => vi.unstubAllGlobals());

  it("asks which run when several are going, and starts bound to the one picked", async () => {
    const started: unknown[] = [];
    const run = (id: string, title: string) => ({ id, title, role: "shift", archive: null, state: "armed" });
    stubFetch(({ url, method, body }) => {
      if (method === "POST" && url === "/api/chat/sessions") {
        started.push(body);
        return json({ ...DETAIL.session, id: "s9", purpose: "run", projectId: "p1", runId: (body as { runId: string }).runId });
      }
      if (method !== "GET") return new Response(null, { status: 204 });
      if (url === "/api/chat/sessions") return json({ hosts: ["claude"], sessions: [] });
      if (url === "/api/agents") return json(OVERVIEW);
      if (url === "/api/agents/claude") return json(CLAUDE);
      if (url === "/api/settings") return json({ settings: { voice: DEFAULT_VOICE, toolDensity: "list" }, hasOwnBackground: false });
      if (url === "/api/projects/p1/runs") return json({ runs: [run("export-notes", "Export notes"), run("tidy-logs", "Tidy logs"), { ...run("old", "Old"), state: "ended" }] });
      return json(DETAIL);
    });
    renderWithProviders(
      <MemoryRouter>
        <ChatView sessionId={null} place="panel" purpose="run" projectId="p1" />
      </MemoryRouter>,
    );
    const user = userEvent.setup();
    await user.type(await screen.findByRole("textbox", { name: "Write a message" }), "How is it going?");
    // A project alone does not say which run: nothing is sent until one is picked.
    await screen.findByTestId("chat-run-pick");
    expect(screen.getByRole("button", { name: "Send" })).toBeDisabled();
    await user.click(screen.getByRole("combobox", { name: "Which run is this about?" }));
    await user.click(await screen.findByRole("option", { name: "Tidy logs" }));
    expect(screen.queryByRole("option", { name: "Old" })).toBeNull();
    await user.click(screen.getByRole("button", { name: "Send" }));
    await waitFor(() => { expect(started).toHaveLength(1); });
    expect(started[0]).toMatchObject({ purpose: "run", projectId: "p1", runId: "tidy-logs" });
  });
});
