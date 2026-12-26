import { APPROVAL_POLICIES } from "@contracts/catalog";
import { ActionCatalog } from "@shared/catalog/catalog";
import type { SessionDetail } from "@contracts/chat";
import type { ModelPreferences } from "@contracts/settings";
import { DEFAULT_VOICE } from "@contracts/settings";
import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { agentOf, connectionOf, modelOf, overviewOf } from "../../../test/agents";
import { stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { ChatView } from "./ChatView";

const CLAUDE = agentOf("claude", [], {
  title: "Claude Code",
  listsModels: true,
  connections: [
    connectionOf("sign-in", { models: [modelOf("opus"), modelOf("sonnet"), modelOf("haiku"), modelOf("fable"), modelOf("mine", { origin: "configured" })] }),
    connectionOf("work", { label: "Work", models: [modelOf("opus"), modelOf("sonnet")] }),
  ],
});

/** Fable first, sonnet hidden and haiku turned off on the sign-in connection; nothing chosen for the other connection. */
const CHOICES: ModelPreferences = { connections: { "claude/sign-in": { order: ["fable", "opus"], hidden: ["sonnet"], disabled: ["haiku"] } }, roles: {}, projects: {} };

const detailOf = (model: string | null, connection: string | null = null): SessionDetail => ({
  session: { id: "s1", host: "claude", connection, model, effort: null, purpose: "assistant", projectId: null, shiftId: null, title: "A talk", state: "idle", askBefore: "writes", skills: [], createdAt: "2026-12-13T10:00:00Z", character: { character: null, from: null } },
  entries: [],
  pending: [],
  events: [{ seq: 1, turn: 1, at: "2026-12-13T10:00:00Z", event: { kind: "message", role: "assistant", text: "Ready." } }],
  lastSeq: 1,
  turn: 1,
  partial: "",
  thinking: "",
  queue: { revision: 0, mode: "each", messages: [] },
});

let detail: SessionDetail;
let models: ModelPreferences;
let changes: unknown[];

const options = async (label: string): Promise<string[]> => {
  if (screen.queryAllByLabelText(label).length === 0) await userEvent.click(await screen.findByTestId("chat-seat"));
  const [picker] = await screen.findAllByLabelText(label);
  if (picker === undefined) throw new Error(`the ${label} picker is missing`);
  await userEvent.click(picker);
  const listed = (await screen.findAllByRole("option")).map((option) => option.textContent);
  await userEvent.keyboard("{Escape}");
  return listed;
};

const open = async (sessionId: string | null) => {
  const catalog = new ActionCatalog(APPROVAL_POLICIES.never);
  renderWithProviders(
    <MemoryRouter>
      <ChatView sessionId={sessionId} place="page" />
    </MemoryRouter>,
    { catalog },
  );
  if (sessionId !== null) await screen.findByText("Ready.");
  return catalog;
};

describe("the models a conversation's picker lists", () => {
  beforeEach(() => {
    models = CHOICES;
    changes = [];
    stubFetch(({ url, method, body }) => {
      if (method === "PATCH") changes.push(body);
      if (method !== "GET") return new Response(null, { status: 204 });
      if (url === "/api/chat/sessions") return Response.json({ hosts: ["claude"], sessions: [] });
      if (url === "/api/agents") return Response.json(overviewOf(["claude"], { titles: { claude: "Claude Code" } }));
      if (url === "/api/agents/claude") return Response.json(CLAUDE);
      if (url === "/api/settings") return Response.json({ settings: { voice: DEFAULT_VOICE, models }, hasOwnBackground: false });
      return Response.json(detail);
    });
  });

  afterEach(() => vi.unstubAllGlobals());

  it("lists them in the person's order, without the hidden one and the one turned off", async () => {
    await open(null);
    await waitFor(async () => { expect(await options("Model")).toEqual(["fable", "opus", "mine"]); });
  });

  it("keeps each connection's models to that connection's own choices", async () => {
    detail = detailOf(null, "work");
    await open("s1");
    // Sonnet is hidden on the sign-in connection only.
    await waitFor(async () => { expect(await options("Model")).toEqual(["opus", "sonnet"]); });
  });

  it("lists an agent once for each connection, and moves the conversation to the one picked", async () => {
    detail = detailOf(null);
    await open("s1");
    await waitFor(async () => { expect(await options("Agent")).toEqual(["Claude Code", "Claude Code · Work"]); });
    if (screen.queryAllByLabelText("Agent").length === 0) await userEvent.click(screen.getByTestId("chat-seat"));
    const [picker] = await screen.findAllByLabelText("Agent");
    if (picker === undefined) throw new Error("the agent picker is missing");
    await userEvent.click(picker);
    await userEvent.click(await screen.findByRole("option", { name: "Claude Code · Work" }));
    await waitFor(() => { expect(changes).toEqual([{ connection: "work", model: null, effort: null }]); });
  });

  it("moves the conversation to the connection an agent names", async () => {
    detail = detailOf("opus");
    const catalog = await open("s1");
    await waitFor(async () => { expect(await options("Agent")).toHaveLength(2); });
    await catalog.execute({ key: "chat.seat", args: { connection: "work" }, idempotencyKey: "to-work" });
    await waitFor(() => { expect(changes).toEqual([{ connection: "work", model: null }]); });
  });

  it("gives a role its own order when it has one", async () => {
    models = { ...CHOICES, roles: { chat: { "claude/sign-in": ["mine", "opus"] } } };
    await open(null);
    await waitFor(async () => { expect(await options("Model")).toEqual(["mine", "opus", "fable"]); });
  });

  it("keeps a hidden model working where it is already chosen, with nothing to say about it", async () => {
    detail = detailOf("sonnet");
    await open("s1");
    await waitFor(async () => { expect(await options("Model")).toEqual(["fable", "opus", "sonnet", "mine"]); });
    expect(screen.queryByTestId("model-flag")).toBeNull();
  });

  it("says a chosen model is turned off, and still shows it so another can be picked", async () => {
    detail = detailOf("haiku");
    await open("s1");
    const flag = await screen.findByTestId("model-flag");
    expect(flag).toHaveAttribute("data-flag", "disabled");
    expect(flag).toHaveTextContent("haiku is turned off in Settings. Pick another model.");
    expect(await options("Model")).toEqual(["fable", "opus", "haiku", "mine"]);
  });

  it("says a chosen model its agent no longer lists is kept, and removes nothing", async () => {
    detail = detailOf("mine");
    await open("s1");
    const flag = await screen.findByTestId("model-flag");
    expect(flag).toHaveAttribute("data-flag", "unreported");
    expect(flag).toHaveTextContent("Claude Code no longer lists mine. It is kept as you chose it and may not run.");
  });

  it("still lists what there is when the choices name models the agent stopped listing", async () => {
    models = { connections: { "claude/sign-in": { order: ["gone", "haiku", "also-gone"], hidden: ["never-was"], disabled: [] } }, roles: {}, projects: {} };
    await open(null);
    await waitFor(async () => { expect(await options("Model")).toEqual(["haiku", "opus", "sonnet", "fable", "mine"]); });
  });
});
