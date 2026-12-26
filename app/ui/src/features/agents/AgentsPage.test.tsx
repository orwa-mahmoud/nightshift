import type { AgentInfo, AgentsOverview } from "@contracts/agents";
import { APPROVAL_POLICIES } from "@contracts/catalog";
import { ActionCatalog } from "@shared/catalog/catalog";
import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter, useLocation } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { UpdatesReport } from "@contracts/updates";
import { UP_TO_DATE } from "../../../test/updates";
import { renderWithProviders } from "../../../test/render";
import { agentOf, connectionOf as connection, modelOf as model, overviewOf, pluginOf as plugin } from "../../../test/agents";
import { stubFetch } from "../../../test/fetch-stub";
import { UpdateActions } from "@shared/updates/UpdateActions";
import { AgentActions } from "./AgentActions";
import { AgentsPage } from "./AgentsPage";
import { ManageAgentActions } from "./ManageAgentActions";

const TITLES: Readonly<Record<string, string>> = { claude: "Claude Code", codex: "Codex", cursor: "Cursor", antigravity: "Antigravity", chatty: "Chatty" };

const NO_PLUGIN = plugin({ state: "absent", installed: false, version: null, compatible: false, root: null, hooks: "off" });

const agent = (overrides: Partial<AgentInfo> & Pick<AgentInfo, "host">): AgentInfo =>
  agentOf(overrides.host, [], {
    title: TITLES[overrides.host] ?? overrides.host,
    defaultConnection: overrides.connection === "api-key" ? "api-key" : "sign-in",
    connections: [connection("sign-in"), connection("api-key", { keyVariable: "AGENT_API_KEY", hasKey: overrides.connection === "api-key" })],
    ...overrides,
  });

const SEEDED: readonly AgentInfo[] = [
  agent({
    host: "claude",
    plugin: NO_PLUGIN,
    connections: [
      connection("sign-in", {
        provider: "Anthropic",
        models: [model("opus", { default: true, efforts: ["low", "high"] }), model("fable[1m]"), model("by-hand", { origin: "configured", alias: "Mine", contextWindow: 200000 })],
      }),
      connection("api-key", { provider: "Anthropic", keyVariable: "ANTHROPIC_API_KEY", hasKey: false }),
      connection("work", { label: "Work Bedrock", keyVariable: "WORK_TOKEN", hasKey: false, origin: "configured", models: [model("opus", { contextWindow: 1000000 })] }),
    ],
    models: ["opus", "fable[1m]", "by-hand"],
  }),
  agent({ host: "codex", connection: "api-key", plugin: plugin({ state: "skills-only", installed: false, compatible: false, hooks: "off" }) }),
  agent({
    host: "cursor",
    signedIn: "no",
    connection: "none",
    plugin: plugin({ state: "unknown", installed: false, version: null, compatible: false, installable: false, root: null, hooks: "unknown", verify: "Open Cursor, then Settings and Plugins, and look for Nightshift." }),
  }),
  agent({ host: "antigravity", installed: false, path: null, version: null, signedIn: "unknown", connection: "none" }),
  agent({ host: "chatty", capabilities: { chat: true, shift: false, schedule: false, signInProbe: true, apiKey: false, pluginInstall: false, chatEffort: "none", shiftEffort: "none", chatCompact: false, chatPlanMode: false }, plugin: NO_PLUGIN }),
];

let agents: AgentInfo[];
let overview: AgentsOverview;
let report: UpdatesReport;

/** The agent a request names, or the overview; a held host answers only when the test lets it. */
const answer = (url: string, held: ReadonlyMap<string, Promise<void>>) => {
  // The page lists models in the person's order, which it reads from their settings.
  if (url === "/api/settings") return Response.json({ settings: { models: { connections: {}, roles: {}, projects: {} } }, hasOwnBackground: false });
  if (url === "/api/updates") return Response.json(report);
  const host = /^\/api\/agents\/([a-z]+)/.exec(url)?.[1];
  const body = host === undefined ? overview : agents.find((entry) => entry.host === host);
  const wait = host === undefined ? undefined : held.get(host);
  const reply = () => new Response(JSON.stringify(body), { status: 200 });
  return wait === undefined ? reply() : wait.then(reply);
};

let calls: { method: string; url: string; body: unknown }[];
/** What the server answers a change with, when it refuses it. */
let refusal: { error: string; reason?: string; detail?: string } | null;
let held: Map<string, Promise<void>>;

const start = (at = "/agents") => {
  const catalog = new ActionCatalog();
  renderWithProviders(
    <MemoryRouter initialEntries={[at]}>
      <UpdateActions />
      <AgentActions />
      <ManageAgentActions />
      <AgentsPage />
    </MemoryRouter>,
    { catalog },
  );
  return catalog;
};

const rowOf = async (name: string) => {
  const cell = await screen.findByText(name);
  // The agent's card in the cards layout, or its row in the table.
  const row = cell.closest<HTMLElement>('[role="listitem"], tr');
  if (row === null) throw new Error(`no row for ${name}`);
  return row;
};

describe("the agents screen", () => {
  beforeEach(() => {
    report = UP_TO_DATE;
    calls = [];
    held = new Map();
    agents = [...SEEDED];
    overview = overviewOf(agents.map((entry) => entry.host), { titles: TITLES });
    refusal = null;
    stubFetch(({ url, method, body }) => {
      if (method !== "GET") calls.push({ method, url, body });
      if (method !== "GET" && refusal !== null) return new Response(JSON.stringify(refusal), { status: 400 });
      return answer(url, held);
    });
  });

  afterEach(() => vi.unstubAllGlobals());

  it("marks an agent whose copy works and is older than the newest one, and updates it from its panel", async () => {
    agents = agents.map((entry) => (entry.host === "claude" ? { ...entry, plugin: plugin({ version: "0.55.0" }) } : entry));
    report = { ...UP_TO_DATE, plugin: { newest: "0.99.0", old: [{ host: "claude", title: "Claude Code", version: "0.55.0", updatable: true }] } };
    start();
    expect(await screen.findByText("Nightshift update ready")).toBeInTheDocument();
    await userEvent.click(screen.getByText("Claude Code"));
    expect(await screen.findByText(/Version 0.99.0 is out/)).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Update Nightshift" }));
    await waitFor(() => { expect(calls.map((call) => `${call.method} ${call.url}`)).toEqual(["POST /api/agents/claude/plugin"]); });
  });

  it("shows each agent as it is connected", async () => {
    start();
    expect(within(await rowOf("Claude Code")).getByTestId("agent-connection")).toHaveTextContent("Subscription");
    expect(within(await rowOf("Codex")).getByTestId("agent-connection")).toHaveTextContent("API key");
    expect(within(await rowOf("Cursor")).getByTestId("agent-connection")).toHaveTextContent("Not connected");
    expect(within(await rowOf("Antigravity")).getByTestId("agent-connection")).toHaveTextContent("Sign-in not checked");
    expect(within(await rowOf("Antigravity")).getByText("Not installed")).toBeInTheDocument();
  });

  it("shows an agent installed meanwhile once the person comes back to the page", async () => {
    const install = (host: string) => { agents = agents.map((entry) => (entry.host === host ? { ...entry, installed: true, signedIn: "yes", connection: "subscription", version: "2.0.0" } : entry)); };
    start();
    expect(within(await rowOf("Antigravity")).getByText("Not installed")).toBeInTheDocument();
    install("antigravity");
    act(() => { window.dispatchEvent(new Event("visibilitychange")); });
    await waitFor(async () => { expect(within(await rowOf("Antigravity")).queryByText("Not installed")).not.toBeInTheDocument(); });
  });

  it("looks again for an agent that is not installed when asked in its window", async () => {
    start("/agents?agent=antigravity");
    const again = await screen.findByRole("button", { name: "Check again" });
    agents = agents.map((entry) => (entry.host === "antigravity" ? { ...entry, installed: true, connection: "subscription" } : entry));
    await userEvent.click(again);
    await waitFor(() => { expect(screen.queryByText("Antigravity is not installed on this computer.")).not.toBeInTheDocument(); });
  });

  it("shows each agent as soon as it answers, while a slow one is still loading", async () => {
    let release: (() => void) | undefined;
    held.set("cursor", new Promise<void>((resolve) => {
      release = resolve;
    }));
    start();
    expect(within(await rowOf("Codex")).getByTestId("agent-connection")).toHaveTextContent("API key");
    expect(within(await rowOf("Cursor")).getAllByTestId("agent-loading").length).toBeGreaterThan(0);
    release?.();
    expect(await within(await rowOf("Cursor")).findByTestId("agent-connection")).toHaveTextContent("Not connected");
  });

  it("gives a missing agent its install step and a signed-out one its sign-in step", async () => {
    start();
    await userEvent.click(await screen.findByText("Antigravity"));
    expect(await screen.findByText("Antigravity is not installed on this computer.")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Open Antigravity's steps" })).toHaveAttribute("href", "https://example.test/antigravity");
    await userEvent.keyboard("{Escape}");
    await userEvent.click(await screen.findByText("Cursor"));
    await userEvent.click(await screen.findByRole("button", { name: "Sign in to Cursor" }));
    await waitFor(() => { expect(calls).toEqual([{ method: "POST", url: "/api/agents/cursor/sign-in", body: {} }]); });
  });

  it("saves a typed key straight to the server, never through an action", async () => {
    const catalog = start();
    await userEvent.click(await screen.findByText("Cursor"));
    await userEvent.type(await screen.findByLabelText("API key for Cursor"), "  typed by hand  ");
    await userEvent.click(screen.getByRole("button", { name: "Save the key" }));
    await waitFor(() => { expect(calls).toEqual([{ method: "PUT", url: "/api/agents/cursor/key", body: { key: "typed by hand" } }]); });
    // Every action about an agent names it, its seat, its connection or what a model of it can do, and none has a place for a key.
    for (const entry of catalog.list().filter((candidate) => candidate.key.startsWith("agent."))) {
      const described = catalog.describe(entry.key);
      const { properties } = (described?.jsonSchema ?? described?.arguments ?? { properties: {} }) as { readonly properties: Readonly<Record<string, unknown>> };
      expect(["host", "seat", "connection", "model", "alias", "contextWindow", "capabilities", "efforts"]).toEqual(expect.arrayContaining(Object.keys(properties)));
    }
  });

  it("says in its own words why a change was refused, and never shows the server's English", async () => {
    refusal = { error: "invalid-request", reason: "key-shape", detail: "an API key is one line of 8 to 512 characters with no spaces" };
    start();
    await userEvent.click(await screen.findByText("Cursor"));
    await userEvent.type(await screen.findByLabelText("API key for Cursor"), "x");
    await userEvent.click(screen.getByRole("button", { name: "Save the key" }));
    expect(await screen.findByText("An API key is one line of 8 to 512 characters with no spaces.")).toBeInTheDocument();
    expect(screen.queryByText(/an API key is one line/)).toBeNull();
    // A reason the page has no words for falls back to what went wrong, still without the English.
    refusal = { error: "invalid-request", reason: "something-new", detail: "a brand new refusal" };
    await userEvent.click(screen.getByRole("button", { name: "Save the key" }));
    expect(await screen.findByText("That request is missing something or has a value the app does not accept.")).toBeInTheDocument();
    expect(screen.queryByText(/a brand new refusal/)).toBeNull();
  });

  it("removes a key once the person confirms, and holds an agent's removal for approval", async () => {
    const catalog = start();
    await userEvent.click(await screen.findByText("Codex"));
    await userEvent.click(await screen.findByRole("button", { name: "Remove the key" }));
    expect(calls).toEqual([]);
    await userEvent.click(within(await screen.findByRole("dialog", { name: "Remove the key?" })).getByRole("button", { name: "Remove the key" }));
    await waitFor(() => { expect(calls).toEqual([{ method: "DELETE", url: "/api/agents/codex/key", body: undefined }]); });
    const receipt = await catalog.execute({ key: "agent.key.remove", args: { host: "codex" }, idempotencyKey: "agent-remove" });
    expect(receipt.status).toBe("awaiting-approval");
    expect(calls).toHaveLength(1);
  });

  it("takes Escape back from the question to the agent, and asks before the agent closes over what was typed", async () => {
    start();
    await userEvent.click(await screen.findByText("Codex"));
    const agent = await screen.findByRole("dialog", { name: "Codex" });
    await userEvent.click(within(agent).getByRole("button", { name: "Add a connection" }));
    const name = within(agent).getByLabelText("Name");
    await userEvent.type(name, "mine");
    await userEvent.click(within(agent).getByRole("button", { name: "Remove the key" }));
    await screen.findByRole("dialog", { name: "Remove the key?" });
    await userEvent.keyboard("{Escape}");
    await waitFor(() => { expect(screen.queryByRole("dialog", { name: "Remove the key?" })).toBeNull(); });
    expect(agent).toBeInTheDocument();
    expect(name).toHaveValue("mine");
    await userEvent.keyboard("{Escape}");
    await screen.findByRole("dialog", { name: "Close without saving?" });
    await userEvent.keyboard("{Escape}");
    await waitFor(() => { expect(screen.queryByRole("dialog", { name: "Close without saving?" })).toBeNull(); });
    expect(name).toHaveValue("mine");
    await userEvent.keyboard("{Escape}");
    await userEvent.click(within(await screen.findByRole("dialog", { name: "Close without saving?" })).getByRole("button", { name: "Close without saving" }));
    await waitFor(() => { expect(screen.queryByRole("dialog")).toBeNull(); });
    expect(calls).toEqual([]);
  });

  it("closes an agent on one Escape while nothing is typed in the forms open in it", async () => {
    start();
    await userEvent.click(await screen.findByText("Codex"));
    const agent = await screen.findByRole("dialog", { name: "Codex" });
    await userEvent.click(within(agent).getByRole("button", { name: "Add a connection" }));
    await userEvent.type(within(agent).getByLabelText("Name"), "m{Backspace}");
    await userEvent.keyboard("{Escape}");
    await waitFor(() => { expect(screen.queryByRole("dialog")).toBeNull(); });
  });

  it("names a new connection from what the person calls it, and never writes over one that is there", async () => {
    start();
    await userEvent.click(await screen.findByText("Claude Code"));
    const agent = await screen.findByRole("dialog", { name: "Claude Code" });
    await userEvent.click(within(agent).getByRole("button", { name: "Add a connection" }));
    const name = within(agent).getByLabelText("Name");
    expect(name).toHaveFocus();
    const save = within(agent).getByRole("button", { name: "Save the connection" });
    await userEvent.type(name, "Work");
    expect(save).toBeDisabled();
    expect(within(agent).getByText("This agent already has a connection with this short name.")).toBeInTheDocument();
    await userEvent.type(name, " in Zürich");
    await userEvent.click(save);
    await waitFor(() => { expect(calls).toEqual([{ method: "PUT", url: "/api/agents/claude/connections/work-in-zurich", body: { label: "Work in Zürich", environment: {} } }]); });
  });

  describe("a connection of the person's own", () => {
    const work = connection("work", { label: "Work Bedrock", provider: "Amazon", keyVariable: "WORK_TOKEN", hasKey: true, origin: "configured", environment: { AWS_REGION: "eu-west-1" } });
    const openWork = async () => {
      agents = agents.map((entry) => (entry.host === "claude" ? { ...entry, connections: [connection("sign-in"), work] } : entry));
      start();
      await userEvent.click(await screen.findByText("Claude Code"));
      const agent = within(await screen.findByRole("dialog", { name: "Claude Code" }));
      await userEvent.click(agent.getByRole("button", { name: "Edit Work Bedrock" }));
      return agent;
    };

    it("changes with what it held kept, under the name plans and schedules know it by, and leaves its key alone", async () => {
      const agent = await openWork();
      expect(agent.getByLabelText("Short name")).toBeDisabled();
      expect(agent.getByLabelText("New key")).toHaveValue("");
      const name = agent.getByLabelText("Name");
      await userEvent.clear(name);
      await userEvent.type(name, "Work EU");
      await userEvent.clear(agent.getByLabelText("Provider"));
      await userEvent.click(agent.getByRole("button", { name: "Save the connection" }));
      await waitFor(() => { expect(calls).toEqual([{ method: "PUT", url: "/api/agents/claude/connections/work", body: { label: "Work EU", keyVariable: "WORK_TOKEN", environment: { AWS_REGION: "eu-west-1" } } }]); });
      await waitFor(() => { expect(agent.queryByLabelText("Short name")).toBeNull(); });
    });

    it("takes a new key in place of the saved one, sent on its own and never with the settings", async () => {
      const agent = await openWork();
      await userEvent.type(agent.getByLabelText("New key"), "replacement-value");
      await userEvent.click(agent.getByRole("button", { name: "Save the connection" }));
      await waitFor(() => { expect(calls.slice(1)).toEqual([{ method: "PUT", url: "/api/agents/claude/connections/work/key", body: { key: "replacement-value" } }]); });
    });
  });

  it("installs Nightshift into an agent after a yes", async () => {
    start();
    await userEvent.click(await screen.findByText("Claude Code"));
    await userEvent.click(await screen.findByRole("button", { name: "Install Nightshift" }));
    expect(calls).toEqual([]);
    await userEvent.click(await screen.findByRole("button", { name: "Install" }));
    await waitFor(() => { expect(calls).toEqual([{ method: "POST", url: "/api/agents/claude/plugin", body: undefined }]); });
  });

  it("lists an agent's models under the connection they belong to, the ones added by hand among them", async () => {
    start();
    expect(await within(await rowOf("Claude Code")).findByText(/3 models/)).toBeInTheDocument();
    await userEvent.click(await screen.findByText("Claude Code"));
    const cards = await screen.findAllByTestId("agent-connection-card");
    const [signIn, , work] = cards;
    if (signIn === undefined || work === undefined) throw new Error("the connections are missing");
    const listed = within(signIn).getAllByTestId("agent-model");
    expect(listed.map((row) => row.querySelector(".mantine-Badge-label")?.textContent)).toEqual(["opus", "fable[1m]", "by-hand"]);
    expect(within(signIn).getByText("Provider: Anthropic")).toBeInTheDocument();
    const byHand = listed[2];
    if (byHand === undefined) throw new Error("the model added by hand is missing");
    expect(within(byHand).getByText("Mine")).toBeInTheDocument();
    expect(within(byHand).getByText("Added by hand")).toBeInTheDocument();
    expect(within(byHand).getByText("200,000 tokens")).toBeInTheDocument();
    // The same model under another connection keeps that connection's own facts, and an unstated provider is said so.
    expect(within(work).getByText("Work Bedrock")).toBeInTheDocument();
    expect(within(work).getByText("1,000,000 tokens")).toBeInTheDocument();
    expect(within(work).getByText(/Provider not stated/)).toBeInTheDocument();
  });

  it("lists a model the agent names once per effort as one line, and each id on asking", async () => {
    const codex = [model("gpt-5.3-codex"), model("gpt-5.3-codex-high", { carriedEffort: "high" }), model("gpt-5.3-codex-low", { carriedEffort: "low" })];
    agents = agents.map((entry) => (entry.host === "claude" ? { ...entry, connections: [connection("sign-in", { models: [model("auto", { default: true }), ...codex] })] } : entry));
    start();
    await userEvent.click(await screen.findByText("Claude Code"));
    const card = await screen.findByTestId("agent-connection-card");
    expect(within(card).getAllByTestId("agent-model").map((row) => row.querySelector(".mantine-Badge-label")?.textContent)).toEqual(["auto"]);
    const family = within(card).getByTestId("agent-model-family");
    expect(family).toHaveTextContent("gpt-5.3-codex");
    await userEvent.click(within(family).getByRole("button", { name: "Show each id" }));
    expect(within(family).getAllByTestId("agent-model").map((row) => row.querySelector(".mantine-Badge-label")?.textContent)).toEqual(["gpt-5.3-codex", "gpt-5.3-codex-high", "gpt-5.3-codex-low"]);
  });

  it("opens the agent a link names", async () => {
    start("/agents?agent=codex");
    expect(await screen.findByRole("dialog", { name: "Codex" })).toBeInTheDocument();
  });

  it("opens a long list of models on asking, and finds one in it", async () => {
    const many = Array.from({ length: 30 }, (_, at) => model(`model-${String(at)}x`));
    agents = agents.map((entry) => (entry.host === "claude" ? { ...entry, connections: [connection("sign-in", { models: many })] } : entry));
    start();
    await userEvent.click(await screen.findByText("Claude Code"));
    const card = within(await screen.findByTestId("agent-connection-card"));
    expect(card.queryAllByTestId("agent-model")).toHaveLength(0);
    await userEvent.click(card.getByRole("button", { name: "30 models" }));
    expect(card.getAllByTestId("agent-model")).toHaveLength(30);
    await userEvent.type(card.getByRole("searchbox", { name: "Find a model" }), "17x");
    expect(card.getAllByTestId("agent-model")).toHaveLength(1);
  });

  it("keeps what narrows a list of models in sight once the list is short enough to show whole", async () => {
    const listed = Array.from({ length: 8 }, (_, at) => model(`model-${String(at)}`));
    const holding = (models: AgentInfo["connections"][number]["models"]) => agents.map((entry) => (entry.host === "claude" ? { ...entry, connections: [connection("sign-in", { models })] } : entry));
    agents = holding([...listed, model("by-hand", { origin: "configured" })]);
    start();
    await userEvent.click(await screen.findByText("Claude Code"));
    const card = within(await screen.findByTestId("agent-connection-card"));
    await userEvent.click(card.getByRole("button", { name: "9 models" }));
    await userEvent.type(card.getByRole("searchbox", { name: "Find a model" }), "by-hand");
    agents = holding(listed);
    await userEvent.click(card.getByRole("button", { name: "Forget your settings for by-hand" }));
    await userEvent.click(await screen.findByRole("button", { name: "Forget your settings" }));
    await waitFor(() => { expect(card.queryAllByTestId("agent-model")).toHaveLength(0); });
    await userEvent.clear(card.getByRole("searchbox", { name: "Find a model" }));
    expect(card.getAllByTestId("agent-model")).toHaveLength(8);
  });

  it("adds a model by hand to a connection, and shows it once the server kept it", async () => {
    start();
    await userEvent.click(await screen.findByText("Codex"));
    const [signIn] = await screen.findAllByTestId("agent-connection-card");
    if (signIn === undefined) throw new Error("the connection is missing");
    expect(within(signIn).getByText("No models listed")).toBeInTheDocument();
    await userEvent.click(within(signIn).getByRole("button", { name: "Add a model" }));
    await userEvent.type(within(signIn).getByLabelText("Model id"), "gpt-private");
    await userEvent.type(within(signIn).getByLabelText("Your name for it"), "Private");
    agents = agents.map((entry) =>
      entry.host === "codex" ? { ...entry, connections: [connection("sign-in", { models: [model("gpt-private", { alias: "Private", origin: "configured" })] }), ...entry.connections.slice(1)] } : entry,
    );
    await userEvent.click(within(signIn).getByRole("button", { name: "Save the model" }));
    await waitFor(() => { expect(calls).toEqual([{ method: "PUT", url: "/api/agents/codex/connections/sign-in/models/gpt-private", body: { alias: "Private" } }]); });
    expect(await screen.findByText("Private")).toBeInTheDocument();
  });

  it("offers a model the effort levels its agent's models take, and adds another only as a choice of its own", async () => {
    start();
    await userEvent.click(await screen.findByText("Claude Code"));
    const [signIn] = await screen.findAllByTestId("agent-connection-card");
    if (signIn === undefined) throw new Error("the connection is missing");
    await userEvent.click(within(signIn).getByRole("button", { name: "Add a model" }));
    await userEvent.type(within(signIn).getByLabelText("Model id"), "opus-next");
    const efforts = within(signIn).getByRole("combobox", { name: "Effort levels" });
    await userEvent.type(efforts, "hi{Enter}");
    await userEvent.type(efforts, "very high{Enter}");
    expect(calls).toEqual([]);
    await userEvent.clear(efforts);
    await userEvent.type(efforts, "ultra");
    await userEvent.click(await screen.findByRole("option", { name: "Add “ultra”" }));
    await userEvent.click(within(signIn).getByRole("button", { name: "Save the model" }));
    await waitFor(() => { expect(calls).toEqual([{ method: "PUT", url: "/api/agents/claude/connections/sign-in/models/opus-next", body: { efforts: ["high", "ultra"] } }]); });
  });

  it("sends only what a person changed about a listed model, so the rest stays the agent's to say", async () => {
    start();
    await userEvent.click(await screen.findByText("Claude Code"));
    const [signIn] = await screen.findAllByTestId("agent-connection-card");
    if (signIn === undefined) throw new Error("the connection is missing");
    await userEvent.click(within(signIn).getByRole("button", { name: "Edit opus" }));
    await userEvent.type(within(signIn).getByLabelText("Your name for it"), "Everyday{Enter}");
    await waitFor(() => { expect(calls).toEqual([{ method: "PUT", url: "/api/agents/claude/connections/sign-in/models/opus", body: { alias: "Everyday" } }]); });
  });

  it("keeps a connection's line that is no setting, and says why a setting was refused beside it", async () => {
    refusal = { error: "invalid-request", reason: "setting-credential", detail: "WORK_TOKEN looks like a credential" };
    start();
    await userEvent.click(await screen.findByText("Claude Code"));
    const agent = await screen.findByRole("dialog", { name: "Claude Code" });
    await userEvent.click(within(agent).getByRole("button", { name: "Add a connection" }));
    await userEvent.type(within(agent).getByLabelText("Name"), "Lab");
    const settings = within(agent).getByRole("textbox", { name: "Settings" });
    await userEvent.type(settings, "REGION eu");
    await userEvent.click(within(agent).getByRole("button", { name: "Save the connection" }));
    expect(settings).toBeInvalid();
    expect(settings).toHaveValue("REGION eu");
    expect(calls).toEqual([]);
    await userEvent.clear(settings);
    await userEvent.type(settings, "WORK_TOKEN=abc");
    await userEvent.click(within(agent).getByRole("button", { name: "Save the connection" }));
    await waitFor(() => { expect(calls).toHaveLength(1); });
    await waitFor(() => { expect(settings).toBeInvalid(); });
  });

  it("tells a copy it cannot inspect, skills alone and no copy apart, and says how to check", async () => {
    start();
    expect(await within(await rowOf("Cursor")).findByText("Nightshift not visible")).toBeInTheDocument();
    expect(await within(await rowOf("Codex")).findByText("Nightshift's skills only")).toBeInTheDocument();
    expect(await within(await rowOf("Claude Code")).findByText("No Nightshift")).toBeInTheDocument();
    await userEvent.click(await screen.findByText("Cursor"));
    expect(await screen.findByText("The app cannot see whether Nightshift is installed in Cursor.")).toBeInTheDocument();
    expect(screen.getByText("Open Cursor, then Settings and Plugins, and look for Nightshift.")).toBeInTheDocument();
    expect(screen.getByTestId("agent-hooks")).toHaveTextContent("Can't tell");
  });

  it("keeps an installed agent installed and signed in when the app itself has no runtime", async () => {
    overview = { ...overview, runtime: { state: "missing", source: null, root: null, version: null, detail: null } };
    start();
    expect(await screen.findByTestId("runtime-notice")).toHaveTextContent("The app found no Nightshift runtime");
    expect(await within(await rowOf("Claude Code")).findByText(/Version 1.0.0/)).toBeInTheDocument();
    await userEvent.click(await screen.findByText("Claude Code"));
    const status = within(await screen.findByTestId("agent-status"));
    expect(status.getByText("Claude Code is signed in.")).toBeInTheDocument();
    expect(status.getByText("/usr/local/bin/claude")).toBeInTheDocument();
  });

  it("says what an agent that only chats does not offer, and still shows the rest of it", async () => {
    start();
    await userEvent.click(await screen.findByText("Chatty"));
    const offers = await screen.findByTestId("agent-offers");
    expect(within(offers).getAllByText("Not offered")).toHaveLength(2);
    expect(within(offers).getByText(/Nothing supervises or revives a shift on Chatty/)).toBeInTheDocument();
    expect(within(offers).getByText("Yes")).toBeInTheDocument();
    expect(screen.getAllByTestId("agent-connection-card")).toHaveLength(2);
  });

  it("says unattended shifts wait on an agent's Nightshift copy until that copy can run them", async () => {
    start();
    await userEvent.click(await screen.findByText("Codex"));
    const offers = await screen.findByTestId("agent-offers");
    expect(within(offers).getByText("Needs Nightshift")).toBeInTheDocument();
    expect(within(offers).getByText(/Codex works a shift with its own Nightshift copy/)).toBeInTheDocument();
    // A copy the app cannot inspect is not called missing.
    await userEvent.click(screen.getByRole("button", { name: "Close" }));
    await userEvent.click(await screen.findByText("Cursor"));
    expect(within(await screen.findByTestId("agent-offers")).queryByText("Needs Nightshift")).toBeNull();
  });

  describe("what an agent changes of the agents", () => {
    const Address = () => {
      const { pathname, search } = useLocation();
      return <p data-testid="address">{`${pathname}${search}`}</p>;
    };

    /** The actions as an agent calls them, each run at once, with every agent read. */
    const open = async () => {
      const catalog = new ActionCatalog(APPROVAL_POLICIES.never);
      renderWithProviders(
        <MemoryRouter initialEntries={["/agents"]}>
          <Address />
          <ManageAgentActions />
          <AgentsPage />
        </MemoryRouter>,
        { catalog },
      );
      expect(await within(await rowOf("Claude Code")).findByTestId("agent-connection")).toBeInTheDocument();
      let made = 0;
      return (key: string, args: Readonly<Record<string, unknown>>) => {
        made += 1;
        return catalog.execute({ key, args: { host: "claude", ...args }, idempotencyKey: `made-${String(made)}` });
      };
    };

    it("adds a model with what the call says of it, and refuses one that is there or an effort no model takes", async () => {
      const call = await open();
      const there = await call("agent.model.add", { model: "opus" });
      expect(there.detail).toContain("opus already");
      const effort = await call("agent.model.add", { model: "opus-next", efforts: ["low", "hihg"] });
      expect(effort.detail).toContain("low, high");
      expect(calls).toEqual([]);
      await call("agent.model.add", { model: "opus-next", connection: "work", efforts: ["low"] });
      expect(calls).toEqual([{ method: "PUT", url: "/api/agents/claude/connections/work/models/opus-next", body: { efforts: ["low"] } }]);
    });

    it("changes only what the call names of a model, and refuses one the connection does not list", async () => {
      const call = await open();
      const unlisted = await call("agent.model.change", { model: "opsu", alias: "Big" });
      expect(unlisted.detail).toContain("opus");
      const nothing = await call("agent.model.change", { model: "opus" });
      expect(nothing.status).toBe("failed");
      expect(calls).toEqual([]);
      await call("agent.model.change", { model: "by-hand", alias: null });
      expect(calls).toEqual([{ method: "PUT", url: "/api/agents/claude/connections/sign-in/models/by-hand", body: { alias: null } }]);
    });

    it("takes off a model the person added, and refuses one that is only the agent's", async () => {
      const call = await open();
      const listed = await call("agent.model.remove", { model: "opus" });
      expect(listed.detail).toContain("by-hand (Mine)");
      expect(calls).toEqual([]);
      await call("agent.model.remove", { model: "by-hand" });
      expect(calls).toEqual([{ method: "DELETE", url: "/api/agents/claude/connections/sign-in/models/by-hand", body: undefined }]);
    });

    it("chooses the default connection, and refuses one that has no key saved or is not there", async () => {
      const call = await open();
      const keyless = await call("agent.connection.setDefault", { connection: "api-key" });
      expect(keyless.detail).toContain("sign-in, work (Work Bedrock)");
      const missing = await call("agent.connection.setDefault", { connection: "wrok" });
      expect(missing.detail).toContain("work (Work Bedrock)");
      expect(calls).toEqual([]);
      await call("agent.connection.setDefault", { connection: "work" });
      expect(calls).toEqual([{ method: "PUT", url: "/api/agents/claude/default-connection", body: { connection: "work" } }]);
    });

    it("opens the form of a connection for the person each time it is asked, and stays where it is for one that is not theirs", async () => {
      const call = await open();
      const signIn = await call("agent.connection.ask", { connection: "sign-in" });
      expect(signIn.detail).toContain("work (Work Bedrock)");
      expect(screen.getByTestId("address")).toHaveTextContent(/^\/agents$/);
      await call("agent.connection.ask", { connection: "work" });
      const dialog = await screen.findByRole("dialog", { name: "Claude Code" });
      expect(await within(dialog).findByLabelText("Name")).toHaveValue("Work Bedrock");
      await userEvent.click(within(dialog).getByRole("button", { name: "Cancel" }));
      expect(within(dialog).queryByLabelText("Name")).toBeNull();
      await call("agent.connection.ask", { connection: "work" });
      expect(await within(dialog).findByLabelText("Name")).toHaveValue("Work Bedrock");
      expect(calls).toEqual([]);
    });
  });
});
