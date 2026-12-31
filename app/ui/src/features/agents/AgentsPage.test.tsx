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
  agent({ host: "codex", connection: "api-key", signedIn: "no", defaultConnection: "api-key", connections: [connection("sign-in", { entry: "absent" }), connection("api-key", { keyVariable: "CODEX_API_KEY", hasKey: true, models: [] })], plugin: plugin({ state: "skills-only", installed: false, compatible: false, hooks: "off" }) }),
  agent({
    host: "cursor",
    signedIn: "no",
    connection: "none",
    plugin: plugin({ state: "unknown", installed: false, version: null, compatible: false, installable: false, root: null, hooks: "unknown", verify: "Open Cursor, then Settings and Plugins, and look for Nightshift." }),
  }),
  agent({ host: "antigravity", installed: false, path: null, version: null, signedIn: "unknown", connection: "none", connections: [connection("sign-in", { entry: "absent" }), connection("api-key", { keyVariable: "GEMINI_API_KEY", hasKey: false })] }),
  agent({ host: "chatty", capabilities: { chat: true, shift: false, schedule: false, signInProbe: true, apiKey: false, pluginInstall: false, chatEffort: "none", shiftEffort: "none", chatCompact: false, toolSelection: false, accounts: false }, plugin: NO_PLUGIN }),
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

/** The window that adds a connection, with an agent picked in it. */
const adding = async (name: string) => {
  await userEvent.click(screen.getByRole("button", { name: "Add a connection" }));
  const dialog = within(await screen.findByRole("dialog", { name: "Add a connection" }));
  await userEvent.click(dialog.getByRole("combobox", { name: "Agent" }));
  await userEvent.click(await screen.findByRole("option", { name }));
  return dialog;
};

const Address = () => {
  const { pathname, search } = useLocation();
  return <p data-testid="address">{`${pathname}${search}`}</p>;
};

const start = (at = "/agents") => {
  const catalog = new ActionCatalog();
  renderWithProviders(
    <MemoryRouter initialEntries={[at]}>
      <UpdateActions />
      <AgentActions />
      <ManageAgentActions />
      <Address />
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
    report = { ...UP_TO_DATE, plugin: { newest: "0.99.0", old: [{ host: "claude", connection: null, title: "Claude Code", version: "0.55.0", updatable: true }] } };
    start();
    expect(await within(await rowOf("Claude Code")).findByText("Nightshift update ready")).toBeInTheDocument();
    await userEvent.click(screen.getByText("Claude Code"));
    expect(await screen.findByText(/Version 0.99.0 is out/)).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Update Nightshift" }));
    await waitFor(() => { expect(calls.map((call) => `${call.method} ${call.url}`)).toEqual(["POST /api/agents/claude/plugin"]); });
  });

  it("shows each connection as an entry of its own, and no agent that is not connected", async () => {
    start();
    const claude = within(await rowOf("Claude Code"));
    await waitFor(() => { expect(claude.getByTestId("agent-connection")).toHaveTextContent("Subscription"); });
    expect(within(await rowOf("Claude Code · Work Bedrock")).getByTestId("agent-connection")).toHaveTextContent("Own connectionNo key saved");
    expect(within(await rowOf("Codex · API key")).getByTestId("agent-connection")).toHaveTextContent("API key");
    // It was signed in once, so it stays and says how it stands.
    expect(within(await rowOf("Cursor")).getByTestId("agent-connection")).toHaveTextContent("SubscriptionSigned out");
    expect(screen.queryByText("Codex")).toBeNull();
    expect(screen.queryByText("Claude Code · API key")).toBeNull();
    expect(screen.queryByText("Antigravity")).toBeNull();
  });

  it("offers the button when nothing is connected", async () => {
    agents = agents.filter((entry) => entry.host === "antigravity");
    overview = overviewOf(["antigravity"], { titles: TITLES });
    start();
    expect(await screen.findByText("Add one, and it can plan and work on your projects.")).toBeInTheDocument();
  });

  it("shows an agent installed meanwhile once the person comes back to the page", async () => {
    start();
    await rowOf("Cursor");
    agents = agents.map((entry) => (entry.host === "antigravity" ? { ...entry, installed: true, signedIn: "yes", connection: "subscription", version: "2.0.0", connections: [connection("sign-in")] } : entry));
    act(() => { window.dispatchEvent(new Event("visibilitychange")); });
    expect(await rowOf("Antigravity")).toHaveTextContent("Version 2.0.0");
  });

  it("looks again for an agent that is not installed when asked in its window", async () => {
    start("/agents?agent=antigravity");
    const again = await screen.findByRole("button", { name: "Check again" });
    agents = agents.map((entry) => (entry.host === "antigravity" ? { ...entry, installed: true, connection: "subscription" } : entry));
    await userEvent.click(again);
    await waitFor(() => { expect(screen.queryByText("Antigravity is not installed on this computer.")).not.toBeInTheDocument(); });
  });

  it("shows each agent as soon as it answers, and one that was there before while it is still asked", async () => {
    overview = { ...overview, remembered: { cursor: ["sign-in"] } };
    let release: (() => void) | undefined;
    held.set("cursor", new Promise<void>((resolve) => {
      release = resolve;
    }));
    start();
    expect(await within(await rowOf("Codex · API key")).findByTestId("agent-connection")).toHaveTextContent("API key");
    expect(within(await rowOf("Cursor")).getAllByTestId("agent-loading").length).toBeGreaterThan(0);
    release?.();
    expect(await within(await rowOf("Cursor")).findByTestId("agent-connection")).toHaveTextContent("Signed out");
  });

  it("says that it is still looking while an agent seen for the first time has not answered", async () => {
    let release: (() => void) | undefined;
    held.set("cursor", new Promise<void>((resolve) => {
      release = resolve;
    }));
    start();
    await rowOf("Codex · API key");
    expect(screen.getByRole("status")).toBeInTheDocument();
    release?.();
    await rowOf("Cursor");
    await waitFor(() => { expect(screen.queryByRole("status")).toBeNull(); });
  });

  it("gives a missing agent its install step where it is added, and a signed-out one its sign-in step", async () => {
    start();
    await rowOf("Cursor");
    const dialog = await adding("Antigravity · Not installed");
    expect(await dialog.findByText("Antigravity is not installed on this computer.")).toBeInTheDocument();
    expect(dialog.getByRole("link", { name: "Open Antigravity's steps" })).toHaveAttribute("href", "https://example.test/antigravity");
    await userEvent.keyboard("{Escape}");
    await userEvent.click(await screen.findByText("Cursor"));
    await userEvent.click(await screen.findByRole("button", { name: "Sign in to Cursor" }));
    await waitFor(() => { expect(calls).toEqual([{ method: "POST", url: "/api/agents/cursor/sign-in", body: {} }]); });
  });

  it("adds a typed key straight to the server under its own name, never through an action, and opens it", async () => {
    const catalog = start();
    await rowOf("Cursor");
    const dialog = await adding("Cursor");
    // Its subscription is there already, so a key is all that is left to add.
    expect(dialog.queryByRole("radio")).toBeNull();
    const name = await dialog.findByLabelText("Name");
    expect(name).toHaveValue("API key");
    await userEvent.clear(name);
    await userEvent.type(name, "Work");
    await userEvent.click(dialog.getByRole("button", { name: "Add" }));
    expect(dialog.getByText("Enter the key.")).toBeInTheDocument();
    expect(calls).toEqual([]);
    await userEvent.type(dialog.getByLabelText("API key"), "  typed by hand  ");
    agents = agents.map((entry) => (entry.host === "cursor" ? { ...entry, connections: [...entry.connections, connection("work", { kind: "api-key", label: "Work", keyVariable: "AGENT_API_KEY", hasKey: true })] } : entry));
    await userEvent.click(dialog.getByRole("button", { name: "Add" }));
    await waitFor(() => { expect(calls).toEqual([{ method: "PUT", url: "/api/agents/cursor/connections/work", body: { label: "Work", keyVariable: "AGENT_API_KEY", environment: {}, key: "typed by hand" } }]); });
    const added = within(await screen.findByRole("dialog", { name: "Cursor · Work" }));
    expect(added.getByText("A key is saved.")).toBeInTheDocument();
    expect(added.queryByRole("button", { name: "Sign in to Cursor" })).toBeNull();
    // Every action about an agent names it, its seat, its connection or what a model of it can do, and none has a place for a key.
    for (const entry of catalog.list().filter((candidate) => candidate.key.startsWith("agent."))) {
      const described = catalog.describe(entry.key);
      const { properties } = (described?.jsonSchema ?? described?.arguments ?? { properties: {} }) as { readonly properties: Readonly<Record<string, unknown>> };
      expect(["host", "seat", "connection", "model", "alias", "contextWindow", "capabilities", "efforts"]).toEqual(expect.arrayContaining(Object.keys(properties)));
    }
  });

  it("says that another program has an agent's name, and sends the path a person gives in its place", async () => {
    agents = agents.map((each) => (each.host === "claude" ? { ...each, installed: false, path: null, version: null, instead: "/opt/other/claude" } : each));
    start();
    await userEvent.click(await screen.findByText("Claude Code"));
    const dialog = within(await screen.findByRole("dialog", { name: "Claude Code" }));
    expect(await dialog.findByTestId("agent-program-odd")).toHaveTextContent("/opt/other/claude has its name and is not Claude Code.");
    await userEvent.click(dialog.getByRole("button", { name: "Use another program" }));
    await userEvent.type(await dialog.findByRole("textbox", { name: "Full path of the program" }), "/work/bin/claude");
    await userEvent.click(dialog.getByRole("button", { name: "Save" }));
    await waitFor(() => { expect(calls).toContainEqual({ method: "PUT", url: "/api/agents/claude/program", body: { path: "/work/bin/claude" } }); });
  });

  it("offers a subscription only while the agent's is not there, and adds it again after it was removed", async () => {
    const taken = agents.map((entry) => (entry.host === "cursor" ? { ...entry, connections: entry.connections.map((each) => (each.id === "sign-in" ? { ...each, entry: "removed" as const } : each)) } : entry));
    start();
    await userEvent.click(await screen.findByText("Cursor"));
    const open = within(await screen.findByRole("dialog", { name: "Cursor" }));
    await userEvent.click(open.getByRole("button", { name: "Remove" }));
    expect(calls).toEqual([]);
    const before = agents;
    agents = taken;
    await userEvent.click(within(await screen.findByRole("dialog", { name: "Remove?" })).getByRole("button", { name: "Remove" }));
    await waitFor(() => { expect(calls).toEqual([{ method: "DELETE", url: "/api/agents/cursor/connections/sign-in", body: undefined }]); });
    await waitFor(() => { expect(screen.queryByText("Cursor")).toBeNull(); });
    const dialog = await adding("Cursor");
    await userEvent.click(await dialog.findByRole("radio", { name: "Subscription" }));
    agents = before;
    await userEvent.click(dialog.getByRole("button", { name: "Add" }));
    await waitFor(() => { expect(calls.slice(1)).toEqual([{ method: "POST", url: "/api/agents/cursor/connections/sign-in", body: undefined }]); });
    expect(await screen.findByRole("dialog", { name: "Cursor" })).toBeInTheDocument();
  });

  it("says in its own words why a change was refused, and never shows the server's English", async () => {
    refusal = { error: "invalid-request", reason: "key-shape", detail: "an API key is one line of 8 to 512 characters with no spaces" };
    start();
    await rowOf("Cursor");
    const dialog = await adding("Cursor");
    await userEvent.type(await dialog.findByLabelText("API key"), "x");
    await userEvent.click(dialog.getByRole("button", { name: "Add" }));
    expect(await screen.findByText("An API key is one line of 8 to 512 characters with no spaces.")).toBeInTheDocument();
    expect(screen.queryByText(/an API key is one line/)).toBeNull();
    // A reason the page has no words for falls back to what went wrong, still without the English.
    refusal = { error: "invalid-request", reason: "something-new", detail: "a brand new refusal" };
    await userEvent.click(dialog.getByRole("button", { name: "Add" }));
    expect(await screen.findByText("That request is missing something or has a value the app does not accept.")).toBeInTheDocument();
    expect(screen.queryByText(/a brand new refusal/)).toBeNull();
  });

  it("removes a key once the person confirms, and holds an agent's removal for approval", async () => {
    const catalog = start();
    await userEvent.click(await screen.findByText("Codex · API key"));
    await userEvent.click(await screen.findByRole("button", { name: "Remove" }));
    expect(calls).toEqual([]);
    await userEvent.click(within(await screen.findByRole("dialog", { name: "Remove?" })).getByRole("button", { name: "Remove" }));
    await waitFor(() => { expect(calls).toEqual([{ method: "DELETE", url: "/api/agents/codex/connections/api-key", body: undefined }]); });
    const receipt = await catalog.execute({ key: "agent.key.remove", args: { host: "codex" }, idempotencyKey: "agent-remove" });
    expect(receipt.status).toBe("awaiting-approval");
    expect(calls).toHaveLength(1);
  });

  it("takes Escape back from the question to the entry, and asks before it closes over what was typed", async () => {
    start();
    await userEvent.click(await screen.findByText("Codex · API key"));
    const entry = await screen.findByRole("dialog", { name: "Codex · API key" });
    await userEvent.click(within(entry).getByRole("button", { name: "Edit API key" }));
    const name = within(entry).getByLabelText("Name");
    await userEvent.type(name, "mine");
    await userEvent.click(within(entry).getByRole("button", { name: "Remove" }));
    await screen.findByRole("dialog", { name: "Remove?" });
    await userEvent.keyboard("{Escape}");
    await waitFor(() => { expect(screen.queryByRole("dialog", { name: "Remove?" })).toBeNull(); });
    expect(entry).toBeInTheDocument();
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

  it("closes the window that adds on one Escape while nothing is typed in it", async () => {
    start();
    await rowOf("Cursor");
    const dialog = await adding("Cursor");
    await userEvent.type(await dialog.findByLabelText("API key"), "m{Backspace}");
    await userEvent.keyboard("{Escape}");
    await waitFor(() => { expect(screen.queryByRole("dialog")).toBeNull(); });
  });

  it("gives a new connection a short name of its own from what the person calls it, and never writes over one that is there", async () => {
    start();
    await rowOf("Claude Code");
    const dialog = await adding("Claude Code");
    const name = await dialog.findByLabelText("Name");
    await userEvent.clear(name);
    await userEvent.type(name, "Work");
    await userEvent.type(dialog.getByLabelText("API key"), "another-key");
    await userEvent.click(dialog.getByRole("button", { name: "Add" }));
    await waitFor(() => { expect(calls.map(({ method, url }) => `${method} ${url}`)).toEqual(["PUT /api/agents/claude/connections/work-2"]); });
  });

  it("adds another account under the name the person gives it, and says when an agent can have only one", async () => {
    agents = agents.map((each) => (each.host === "claude" ? { ...each, capabilities: { ...each.capabilities, accounts: true } } : each));
    start();
    await rowOf("Claude Code");
    const dialog = await adding("Claude Code");
    await userEvent.click(await dialog.findByRole("radio", { name: "Another account" }));
    await userEvent.click(dialog.getByRole("button", { name: "Add" }));
    expect(calls).toEqual([]);
    await userEvent.type(dialog.getByLabelText("Name"), "Home");
    await userEvent.click(dialog.getByRole("button", { name: "Add" }));
    await waitFor(() => { expect(calls).toEqual([{ method: "PUT", url: "/api/agents/claude/connections/home", body: { label: "Home", account: true } }]); });
    expect(await screen.findByRole("dialog", { name: /Claude Code/ })).toBeInTheDocument();
  });

  it("signs an account in and installs Nightshift in it, apart from the agent's first one", async () => {
    const account = { signedIn: "no", signedInUntil: null, signingIn: { startable: true, state: "idle", said: null }, signInCommand: "CLAUDE_CONFIG_DIR=/accounts/home claude", terminalPrefix: "CLAUDE_CONFIG_DIR=/accounts/home ", plugin: NO_PLUGIN } as const;
    agents = [agent({ host: "claude", connections: [connection("sign-in"), connection("home", { kind: "sign-in", label: "Home", account })] })];
    overview = overviewOf(["claude"], { titles: TITLES });
    start("/agents?agent=claude&connection=home");
    await userEvent.click(await screen.findByRole("button", { name: "Install Nightshift" }));
    await userEvent.click(await screen.findByRole("button", { name: "Install" }));
    await waitFor(() => { expect(calls).toEqual([{ method: "POST", url: "/api/agents/claude/plugin", body: { connection: "home" } }]); });
    await userEvent.click(screen.getByRole("button", { name: "Sign in to Claude Code · Home" }));
    await waitFor(() => { expect(calls.at(-1)).toMatchObject({ method: "POST", body: { connection: "home" } }); });
  });

  it("refuses a short name the person writes that another connection has", async () => {
    start();
    await rowOf("Claude Code");
    const dialog = await adding("Claude Code");
    await userEvent.type(await dialog.findByLabelText("API key"), "another-key");
    await userEvent.click(dialog.getByRole("button", { name: "Another provider, account or address" }));
    const short = dialog.getByLabelText("Short name");
    await userEvent.clear(short);
    await userEvent.type(short, "work");
    expect(dialog.getByRole("button", { name: "Add" })).toBeDisabled();
    expect(dialog.getByText("This agent already has a connection with this short name.")).toBeInTheDocument();
    expect(calls).toEqual([]);
  });

  describe("a connection of the person's own", () => {
    const work = connection("work", { label: "Work Bedrock", provider: "Amazon", keyVariable: "WORK_TOKEN", hasKey: true, origin: "configured", environment: { AWS_REGION: "eu-west-1" } });
    const openWork = async () => {
      agents = agents.map((entry) => (entry.host === "claude" ? { ...entry, connections: [connection("sign-in"), work] } : entry));
      start();
      await userEvent.click(await screen.findByText("Claude Code · Work Bedrock"));
      const agent = within(await screen.findByRole("dialog", { name: "Claude Code · Work Bedrock" }));
      await userEvent.click(agent.getByRole("button", { name: "Edit Work Bedrock" }));
      await userEvent.click(agent.getByRole("button", { name: "Another provider, account or address" }));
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
      await userEvent.click(agent.getByRole("button", { name: "Save" }));
      await waitFor(() => { expect(calls).toEqual([{ method: "PUT", url: "/api/agents/claude/connections/work", body: { label: "Work EU", keyVariable: "WORK_TOKEN", environment: { AWS_REGION: "eu-west-1" } } }]); });
      await waitFor(() => { expect(agent.queryByLabelText("Short name")).toBeNull(); });
    });

    it("takes a new key in place of the saved one, with what it held kept", async () => {
      const agent = await openWork();
      await userEvent.type(agent.getByLabelText("New key"), "replacement-value");
      await userEvent.click(agent.getByRole("button", { name: "Save" }));
      await waitFor(() => { expect(calls).toEqual([{ method: "PUT", url: "/api/agents/claude/connections/work", body: { label: "Work Bedrock", provider: "Amazon", keyVariable: "WORK_TOKEN", environment: { AWS_REGION: "eu-west-1" }, key: "replacement-value" } }]); });
    });
  });

  it("installs Nightshift into an agent after a yes", async () => {
    start();
    await userEvent.click(await screen.findByText("Claude Code"));
    await userEvent.click(await screen.findByRole("button", { name: "Install Nightshift" }));
    expect(calls).toEqual([]);
    await userEvent.click(await screen.findByRole("button", { name: "Install" }));
    await waitFor(() => { expect(calls).toEqual([{ method: "POST", url: "/api/agents/claude/plugin", body: {} }]); });
  });

  it("lists an agent's models under the connection they belong to, the ones added by hand among them", async () => {
    start();
    expect(await within(await rowOf("Claude Code")).findByText(/3 models/)).toBeInTheDocument();
    await userEvent.click(await screen.findByText("Claude Code"));
    const signIn = await screen.findByTestId("agent-connection-card");
    const listed = within(signIn).getAllByTestId("agent-model");
    expect(listed.map((row) => row.querySelector(".mantine-Badge-label")?.textContent)).toEqual(["opus", "fable[1m]", "by-hand"]);
    expect(within(signIn).getByText("Provider: Anthropic")).toBeInTheDocument();
    const byHand = listed[2];
    if (byHand === undefined) throw new Error("the model added by hand is missing");
    expect(within(byHand).getByText("Mine")).toBeInTheDocument();
    expect(within(byHand).getByText("Added by hand")).toBeInTheDocument();
    expect(within(byHand).getByText("200,000 tokens")).toBeInTheDocument();
    // The same model under another connection keeps that connection's own facts, and an unstated provider is said so.
    await userEvent.keyboard("{Escape}");
    await userEvent.click(await screen.findByText("Claude Code · Work Bedrock"));
    await screen.findByRole("dialog", { name: "Claude Code · Work Bedrock" });
    const work = await screen.findByTestId("agent-connection-card");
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
    expect(await screen.findByRole("dialog", { name: "Codex · API key" })).toBeInTheDocument();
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
    await userEvent.click(await screen.findByText("Codex · API key"));
    const [signIn] = await screen.findAllByTestId("agent-connection-card");
    if (signIn === undefined) throw new Error("the connection is missing");
    expect(within(signIn).getByText("No models listed")).toBeInTheDocument();
    await userEvent.click(within(signIn).getByRole("button", { name: "Add a model" }));
    await userEvent.type(within(signIn).getByLabelText("Model id"), "gpt-private");
    await userEvent.type(within(signIn).getByLabelText("Your name for it"), "Private");
    agents = agents.map((entry) =>
      entry.host === "codex" ? { ...entry, connections: [entry.connections[0] ?? connection("sign-in"), connection("api-key", { keyVariable: "CODEX_API_KEY", hasKey: true, models: [model("gpt-private", { alias: "Private", origin: "configured" })] })] } : entry,
    );
    await userEvent.click(within(signIn).getByRole("button", { name: "Save the model" }));
    await waitFor(() => { expect(calls).toEqual([{ method: "PUT", url: "/api/agents/codex/connections/api-key/models/gpt-private", body: { alias: "Private" } }]); });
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
    await rowOf("Claude Code");
    const dialog = await adding("Claude Code");
    await userEvent.type(await dialog.findByLabelText("API key"), "another-key");
    await userEvent.click(dialog.getByRole("button", { name: "Another provider, account or address" }));
    const settings = dialog.getByRole("textbox", { name: "Settings" });
    await userEvent.type(settings, "REGION eu");
    await userEvent.click(dialog.getByRole("button", { name: "Add" }));
    expect(settings).toBeInvalid();
    expect(settings).toHaveValue("REGION eu");
    expect(calls).toEqual([]);
    await userEvent.clear(settings);
    await userEvent.type(settings, "WORK_TOKEN=abc");
    await userEvent.click(dialog.getByRole("button", { name: "Add" }));
    await waitFor(() => { expect(calls).toHaveLength(1); });
    await waitFor(() => { expect(settings).toBeInvalid(); });
  });

  it("tells a copy it cannot inspect, skills alone and no copy apart, and says how to check", async () => {
    start();
    expect(await within(await rowOf("Cursor")).findByText("Nightshift not visible")).toBeInTheDocument();
    expect(await within(await rowOf("Codex · API key")).findByText("Nightshift's skills only")).toBeInTheDocument();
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
    expect(screen.getByTestId("agent-connection-card")).toBeInTheDocument();
  });

  it("says unattended shifts wait on an agent's Nightshift copy until that copy can run them", async () => {
    start();
    await userEvent.click(await screen.findByText("Codex · API key"));
    const offers = await screen.findByTestId("agent-offers");
    expect(within(offers).getByText("Needs Nightshift")).toBeInTheDocument();
    expect(within(offers).getByText(/Codex works a shift with its own Nightshift copy/)).toBeInTheDocument();
    // A copy the app cannot inspect is not called missing.
    await userEvent.click(screen.getByRole("button", { name: "Close" }));
    await userEvent.click(await screen.findByText("Cursor"));
    expect(within(await screen.findByTestId("agent-offers")).queryByText("Needs Nightshift")).toBeNull();
  });

  describe("what an agent changes of the agents", () => {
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
      const dialog = await screen.findByRole("dialog", { name: "Claude Code · Work Bedrock" });
      expect(await within(dialog).findByLabelText("Name")).toHaveValue("Work Bedrock");
      await userEvent.click(within(dialog).getByRole("button", { name: "Cancel" }));
      expect(within(dialog).queryByLabelText("Name")).toBeNull();
      await call("agent.connection.ask", { connection: "work" });
      expect(await within(dialog).findByLabelText("Name")).toHaveValue("Work Bedrock");
      expect(calls).toEqual([]);
    });
  });
});
