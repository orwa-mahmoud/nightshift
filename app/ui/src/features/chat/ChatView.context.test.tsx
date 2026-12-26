import type { ChatEvent, KeptEvent, SessionDetail } from "@contracts/chat";
import { DEFAULT_VOICE } from "@contracts/settings";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { agentOf, connectionOf, modelOf, overviewOf } from "../../../test/agents";
import { stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { ChatView } from "./ChatView";

const kept = (events: readonly ChatEvent[]): KeptEvent[] => events.map((event, index) => ({ seq: index + 1, turn: 1, at: "2026-12-13T10:00:00Z", event }));

const SAID: readonly ChatEvent[] = [
  { kind: "message", role: "user", text: "How big is the export?" },
  { kind: "message", role: "assistant", text: "About two megabytes." },
];

const detailOf = (over: Partial<SessionDetail["session"]>, events: readonly ChatEvent[]): SessionDetail => ({
  session: { id: "s1", host: "claude", connection: null, model: "small-200k", effort: null, purpose: "assistant", projectId: null, shiftId: null, title: "The export", state: "idle", askBefore: "writes", planMode: false, skills: [], createdAt: "2026-12-13T10:00:00Z", character: { character: null, from: null }, ...over },
  entries: [],
  pending: [],
  events: kept(events),
  lastSeq: events.length,
  turn: 1,
  partial: "",
  thinking: "",
  queue: { revision: 0, mode: "each", messages: [] },
});

const report = (used: number | null, window: number | null, parts: Extract<ChatEvent, { kind: "context" }>["parts"] = {}): ChatEvent => ({ kind: "context", settled: true, used, window, model: null, parts });

/** Claude Code with a small model whose window the person set, a large one, and one nobody names a window for. */
const CLAUDE = agentOf("claude", [], {
  title: "Claude Code",
  capabilities: { chat: true, shift: true, schedule: true, signInProbe: true, apiKey: true, pluginInstall: true, chatEffort: "native", shiftEffort: "native", chatCompact: true, chatPlanMode: false },
  connections: [connectionOf("sign-in", { provider: "Anthropic", models: [modelOf("small-200k", { contextWindow: 200_000 }), modelOf("claude-fable-5-2"), modelOf("brand-new")] })],
});
const CODEX = agentOf("codex", [], { title: "Codex", connections: [connectionOf("sign-in", { models: [modelOf("gpt-5.4")] })] });

let detail: SessionDetail;
let calls: { method: string; url: string; body: unknown }[];

const start = async () => {
  renderWithProviders(
    <MemoryRouter>
      <ChatView sessionId="s1" place="page" />
    </MemoryRouter>,
  );
  await screen.findByText("About two megabytes.");
  return screen.getByTestId("context-ring");
};

const pick = async (label: string, option: string) => {
  if (screen.queryAllByLabelText(label).length === 0) await userEvent.click(await screen.findByTestId("chat-seat"));
  const [picker] = await screen.findAllByLabelText(label);
  if (picker === undefined) throw new Error(`the ${label} picker is missing`);
  await userEvent.click(picker);
  await userEvent.click(await screen.findByRole("option", { name: option }));
};

describe("how much room a conversation has left, by its composer", () => {
  beforeEach(() => {
    calls = [];
    stubFetch(({ url, method, body }) => {
      if (method !== "GET") {
        calls.push({ method, url, body });
        return method === "PATCH" ? Response.json(detail.session) : new Response(null, { status: 204 });
      }
      if (url === "/api/chat/sessions") return Response.json({ hosts: ["claude", "codex"], sessions: [detail.session] });
      if (url === "/api/agents") return Response.json(overviewOf(["claude", "codex"], { titles: { claude: "Claude Code", codex: "Codex" } }));
      if (url === "/api/agents/claude") return Response.json(CLAUDE);
      if (url === "/api/agents/codex") return Response.json(CODEX);
      if (url === "/api/settings") return Response.json({ settings: { voice: DEFAULT_VOICE, contextThresholds: { amber: 60, red: 80 } }, hasOwnBackground: false });
      if (url === "/api/projects") return Response.json({ listPath: "/list", projects: [{ id: "p1", name: "harbor", path: "/work/harbor", state: "ready" }] });
      return Response.json(detail);
    });
  });

  afterEach(() => vi.unstubAllGlobals());

  it("fills a quarter of the ring with 50,000 tokens on a 200,000-token model, the window in its centre", async () => {
    detail = detailOf({}, [...SAID, report(50_000, null)]);
    const ring = await start();
    await waitFor(() => { expect(ring).toHaveAttribute("data-percent", "25"); });
    expect(ring).toHaveAttribute("data-tone", "calm");
    expect(within(ring).getByTestId("context-window")).toHaveTextContent("200k");
    expect(ring).toHaveAccessibleName("How much room the conversation has left: 25% of 200k in use");
  });

  it("turns amber and red at the person's thresholds", async () => {
    detail = detailOf({}, [...SAID, report(130_000, null)]);
    const ring = await start();
    await waitFor(() => { expect(ring).toHaveAttribute("data-tone", "amber"); });
    expect(ring).toHaveAttribute("data-percent", "65");
  });

  it("shows an empty, neutral ring for a model nobody names a window for", async () => {
    detail = detailOf({ model: "brand-new" }, [...SAID, report(50_000, null)]);
    const ring = await start();
    expect(ring).toHaveAttribute("data-tone", "neutral");
    expect(ring).toHaveAttribute("data-percent", "");
    expect(within(ring).getByTestId("context-window")).toHaveTextContent("");
    await userEvent.click(ring);
    const panel = within(await screen.findByTestId("context-panel"));
    expect(panel.getByText("Nobody names this model's window, so no share is shown.")).toBeInTheDocument();
    // What the host did report is still shown, as a count and no share.
    expect(panel.getByText("50,000 tokens")).toBeInTheDocument();
  });

  it("opens to the parts the host reports, names the ones it does not, and compacts on request", async () => {
    detail = detailOf({}, [...SAID, report(50_000, null, { cache: 40_000, "last-turn": 1_200, "session-total": 180_000 })]);
    const ring = await start();
    await userEvent.click(ring);
    const panel = within(await screen.findByTestId("context-panel"));
    expect(panel.getByText("50,000 of 200,000 tokens (25%)")).toBeInTheDocument();
    expect(panel.getByText("200,000 tokens · your own figure for this model")).toBeInTheDocument();
    expect(panel.getByText("40,000 tokens")).toBeInTheDocument();
    expect(panel.getByText("1,200 tokens")).toBeInTheDocument();
    expect(panel.getByText("180,000 tokens")).toBeInTheDocument();
    expect(panel.getByTestId("context-not-reported")).toHaveTextContent("Not reported by Claude Code: Tools");
    await userEvent.click(panel.getByRole("button", { name: "Compact now" }));
    await waitFor(() => { expect(calls).toEqual([{ method: "POST", url: "/api/chat/sessions/s1/compact", body: undefined }]); });
    expect(await panel.findByText("Asked Claude Code to compact. The ring follows once it reports again.")).toBeInTheDocument();
  });

  it("closes with Escape and gives the focus back to the ring", async () => {
    detail = detailOf({}, [...SAID, report(50_000, null)]);
    const ring = await start();
    await userEvent.click(ring);
    expect(await screen.findByTestId("context-panel")).toBeInTheDocument();
    await userEvent.keyboard("{Escape}");
    await waitFor(() => { expect(screen.queryByTestId("context-panel")).toBeNull(); });
    expect(ring).toHaveFocus();
  });

  it("holds a switch to a smaller window back when the conversation exceeds it, and lets the person decide", async () => {
    detail = detailOf({ model: "claude-fable-5-2" }, [...SAID, report(250_000, 1_000_000)]);
    const ring = await start();
    await waitFor(() => { expect(ring).toHaveAttribute("data-percent", "25"); });
    expect(within(ring).getByTestId("context-window")).toHaveTextContent("1M");
    await pick("Model", "small-200k · 200K");
    const asked = within(await screen.findByRole("dialog", { name: "This conversation is larger than that model's window" }));
    expect(asked.getByText(/holds about 250,000 tokens, and the model you picked holds 200,000/)).toBeInTheDocument();
    expect(calls).toEqual([]);
    await userEvent.click(asked.getByRole("button", { name: "Stay where it is" }));
    expect(calls).toEqual([]);
    await pick("Model", "small-200k · 200K");
    await userEvent.click(within(await screen.findByRole("dialog", { name: "This conversation is larger than that model's window" })).getByRole("button", { name: "Switch anyway" }));
    await waitFor(() => { expect(calls).toEqual([{ method: "PATCH", url: "/api/chat/sessions/s1", body: { model: "small-200k" } }]); });
  });

  it("switches at once when the conversation fits, or when either figure is unknown", async () => {
    detail = detailOf({ model: "claude-fable-5-2" }, [...SAID, report(150_000, 1_000_000)]);
    await start();
    await pick("Model", "small-200k · 200K");
    await waitFor(() => { expect(calls).toEqual([{ method: "PATCH", url: "/api/chat/sessions/s1", body: { model: "small-200k" } }]); });
    expect(screen.queryByRole("dialog", { name: "This conversation is larger than that model's window" })).toBeNull();
    await pick("Model", "brand-new");
    await waitFor(() => { expect(calls).toHaveLength(2); });
  });

  it("moves a shift's session to another agent without weighing the conversation, and says it starts from the shift's files", async () => {
    // However large the conversation, the fresh session is sent none of it.
    detail = detailOf({ model: "claude-fable-5-2", purpose: "shift", projectId: "p1", shiftId: "night" }, [...SAID, report(900_000, 1_000_000)]);
    await start();
    await pick("Agent", "Codex");
    await waitFor(() => { expect(calls).toEqual([{ method: "PATCH", url: "/api/chat/sessions/s1", body: { host: "codex" } }]); });
    expect(await screen.findByTestId("switch-fresh")).toHaveTextContent("The new session starts from the shift's own files.");
    expect(screen.queryByRole("dialog", { name: "This conversation is larger than that model's window" })).toBeNull();
  });
});
