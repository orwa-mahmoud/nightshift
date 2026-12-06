import type { AgentInfo } from "@contracts/agents";
import { ActionCatalog } from "@shared/catalog/catalog";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { renderWithProviders } from "../../../test/render";
import { AgentsPage } from "./AgentsPage";

const agent = (overrides: Partial<AgentInfo> & Pick<AgentInfo, "host">): AgentInfo => ({
  cli: overrides.host,
  installed: true,
  version: "1.0.0",
  signedIn: "yes",
  connection: "subscription",
  models: [],
  plugin: { installed: true, version: "0.53.0", compatible: true, installable: true },
  takesApiKey: true,
  guideUrl: `https://example.test/${overrides.host}`,
  ...overrides,
});

const AGENTS: readonly AgentInfo[] = [
  agent({ host: "claude", plugin: { installed: false, version: null, compatible: false, installable: true } }),
  agent({ host: "codex", connection: "api-key" }),
  agent({ host: "cursor", signedIn: "no", connection: "none" }),
  agent({ host: "antigravity", installed: false, version: null, signedIn: "unknown", connection: "none" }),
];
const OVERVIEW = { hosts: AGENTS.map((entry) => entry.host), keychainAvailable: true };

/** The agent a request names, or the overview; a held host answers only when the test lets it. */
const answer = (url: string, held: ReadonlyMap<string, Promise<void>>) => {
  const host = /^\/api\/agents\/([a-z]+)/.exec(url)?.[1];
  const body = host === undefined ? OVERVIEW : AGENTS.find((entry) => entry.host === host);
  const wait = host === undefined ? undefined : held.get(host);
  const reply = () => new Response(JSON.stringify(body), { status: 200 });
  return wait === undefined ? reply() : wait.then(reply);
};

let calls: { method: string; url: string; body: unknown }[];
let held: Map<string, Promise<void>>;

const start = () => {
  const catalog = new ActionCatalog();
  renderWithProviders(
    <MemoryRouter>
      <AgentsPage />
    </MemoryRouter>,
    { catalog },
  );
  return catalog;
};

const rowOf = async (name: string) => {
  const cell = await screen.findByText(name);
  const row = cell.closest("tr");
  if (row === null) throw new Error(`no row for ${name}`);
  return row;
};

describe("the agents screen", () => {
  beforeEach(() => {
    calls = [];
    held = new Map();
    vi.stubGlobal(
      "fetch",
      vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
        const method = init?.method ?? "GET";
        if (method !== "GET") calls.push({ method, url: String(input), body: init?.body === undefined ? undefined : JSON.parse(String(init.body)) });
        return answer(String(input), held);
      }),
    );
  });

  afterEach(() => vi.unstubAllGlobals());

  it("shows each agent as it is connected", async () => {
    start();
    expect(within(await rowOf("Claude Code")).getByTestId("agent-connection")).toHaveTextContent("Subscription");
    expect(within(await rowOf("Codex")).getByTestId("agent-connection")).toHaveTextContent("API key");
    expect(within(await rowOf("Cursor")).getByTestId("agent-connection")).toHaveTextContent("Not connected");
    expect(within(await rowOf("Antigravity")).getByTestId("agent-connection")).toHaveTextContent("Can't tell");
    expect(within(await rowOf("Antigravity")).getByText("Not installed")).toBeInTheDocument();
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
    expect(await screen.findByText(/Cursor is not signed in/)).toBeInTheDocument();
  });

  it("saves a typed key straight to the server, never through an action", async () => {
    const catalog = start();
    await userEvent.click(await screen.findByText("Cursor"));
    await userEvent.type(await screen.findByLabelText("API key for Cursor"), "  cur-key-12345  ");
    await userEvent.click(screen.getByRole("button", { name: "Save the key" }));
    await waitFor(() => expect(calls).toEqual([{ method: "PUT", url: "/api/agents/cursor/key", body: { key: "cur-key-12345" } }]));
    for (const entry of catalog.list().filter((candidate) => candidate.key.startsWith("agent."))) {
      expect(Object.keys(catalog.describe(entry.key)?.arguments.properties ?? {})).toEqual(["host"]);
    }
  });

  it("removes a key with one click, and holds an agent's removal for approval", async () => {
    const catalog = start();
    await userEvent.click(await screen.findByText("Codex"));
    await userEvent.click(await screen.findByRole("button", { name: "Remove the key" }));
    await waitFor(() => expect(calls).toEqual([{ method: "DELETE", url: "/api/agents/codex/key", body: undefined }]));
    const receipt = await catalog.execute({ key: "agent.key.remove", args: { host: "codex" }, idempotencyKey: "agent-remove" });
    expect(receipt.status).toBe("awaiting-approval");
    expect(calls).toHaveLength(1);
  });

  it("installs Nightshift into an agent after a yes", async () => {
    start();
    await userEvent.click(await screen.findByText("Claude Code"));
    await userEvent.click(await screen.findByRole("button", { name: "Install Nightshift" }));
    expect(calls).toEqual([]);
    await userEvent.click(await screen.findByRole("button", { name: "Install" }));
    await waitFor(() => expect(calls).toEqual([{ method: "POST", url: "/api/agents/claude/plugin", body: undefined }]));
  });
});
