import type { AgentSession, AgentSessionsResponse, SessionAgent } from "@contracts/agent-sessions";
import type { ProjectStorage } from "@contracts/health";
import { screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { createMemoryRouter, RouterProvider } from "react-router";
import { afterEach, describe, expect, it, vi } from "vitest";
import { stubFetch } from "../../../../test/fetch-stub";
import { renderWithProviders } from "../../../../test/render";
import { SessionsList } from "./SessionsList";
import { StorageBay } from "./StorageBay";

const GB = 1_000_000_000;
const LIST = "/list";

const session = (id: string, rest: Partial<AgentSession> = {}): AgentSession => ({
  agent: "claude", id, title: `Title of ${id}`, folder: "/w/lamp", bytes: GB, usedAt: 1_700_000_000_000, running: false, pointers: [],
  project: { id: "p1", name: "lamp", path: "/w/lamp", gone: false, temporary: false }, ...rest,
});
const agent = (key: string, rest: Partial<SessionAgent> = {}): SessionAgent => ({ agent: key, state: "read", bytes: 0, sessions: 0, stores: [], unknown: 0, ...rest });

const GONE = session("old", { bytes: 3 * GB, project: { id: null, name: "attic", path: "/w/attic", gone: true, temporary: false } });
const SHARED = session("tab", { agent: "cursor", bytes: null, running: null });
const LOOK: AgentSessionsResponse = {
  agents: [
    agent("claude", { bytes: 4 * GB, sessions: 2 }),
    agent("codex", { state: "changed", unknown: 4 }),
    agent("cursor", { bytes: 2 * GB, sessions: 1, stores: [{ path: "/w/state.db", bytes: 2 * GB, sessions: 1 }] }),
    agent("antigravity", { state: "notInstalled" }),
  ],
  sessions: [session("new", { running: true, pointers: [{ kind: "shift", projectId: "p1", id: "night", title: "Fix the lamp" }] }), GONE, SHARED],
  measured: 3,
  at: 1_700_000_000_000,
};
const ROOM: ProjectStorage = { state: "measured", bytes: GB, at: 1_700_000_000_000, due: false, colour: "none", warnAt: 1, alertAt: 2, parts: { build: GB, worktrees: 0, logs: 0, records: 0 }, trees: [], gives: [] };

const open = (at: string) => {
  const shown: unknown[] = [];
  stubFetch(({ url, method, body }) => {
    if (url.endsWith("/nightshift")) return Response.json({ projects: [{ projectId: "p1", name: "lamp", storage: ROOM }] });
    if (url.endsWith("/show") && method === "POST") {
      shown.push(body);
      return Response.json(null);
    }
    if (url.endsWith("/control-room/sessions")) return Response.json(LOOK);
    return Response.json({ projects: [] });
  });
  const router = createMemoryRouter([{ path: "/", element: <StorageBay listPath={LIST} /> }, { path: LIST, element: <SessionsList /> }], { initialEntries: [at] });
  renderWithProviders(<RouterProvider router={router} />);
  return { shown, router };
};

describe("the storage bay", () => {
  afterEach(() => vi.unstubAllGlobals());

  it("gives each agent its sum, and says of one that changed or is missing what is the matter while the others show", async () => {
    open("/");
    const sums = await screen.findAllByTestId("agent-sum");
    expect(sums.map(({ dataset }) => [dataset.agent, dataset.state])).toEqual([["claude", "read"], ["codex", "changed"], ["cursor", "read"], ["antigravity", "notInstalled"]]);
    expect(sums[0]).toHaveTextContent("4 GB");
    expect(sums[1]).toHaveTextContent("Codex keeps its sessions in a way Nightshift does not know");
    expect(sums[3]).toHaveTextContent("Not installed");
    expect(screen.getByTestId("sessions-total")).toHaveTextContent("6 GB");
  });

  it("opens a session from its block and shows it in the file manager", async () => {
    const { shown } = open("/");
    await userEvent.click(await screen.findByRole("button", { name: /^Title of old, .*Project deleted/ }));
    const dialog = within(await screen.findByRole("dialog"));
    expect(shown).toEqual([]);
    await userEvent.click(dialog.getByRole("button", { name: "Show in its folder" }));
    expect(await dialog.findByText("Shown in the file manager.")).toBeVisible();
    expect(shown).toEqual([{ agent: "claude", id: "old" }]);
  });

  it("leads from an agent to its own sessions in the list", async () => {
    open("/");
    await userEvent.click(await screen.findByRole("link", { name: /Claude Code/ }));
    expect(await screen.findByText("Title of old")).toBeVisible();
    await vi.waitFor(() => { expect(screen.queryByText("Title of tab")).toBeNull(); });
  });
});

describe("the list of sessions", () => {
  afterEach(() => vi.unstubAllGlobals());

  const titles = () => screen.getAllByText(/^Title of/).map(({ textContent }) => textContent);

  it("starts with the largest, one of unknown size last, and marks a deleted project", async () => {
    open(LIST);
    await screen.findByText("Title of old");
    await vi.waitFor(() => { expect(titles()).toEqual(["Title of old", "Title of new", "Title of tab"]); });
    expect(screen.getByText("Project deleted")).toBeVisible();
    expect(screen.getByRole("link", { name: "Fix the lamp" })).toHaveAttribute("href", "/projects/p1/shifts/night");
  });

  it.each([["f_folder=gone", "Title of old"], ["f_pointers=somewhere", "Title of new"], ["f_running=unknown", "Title of tab"], ["f_project=%2Fw%2Fattic", "Title of old"], ["q=tab", "Title of tab"]])("is narrowed by %s", async (search, left) => {
    open(`${LIST}?${search}`);
    await vi.waitFor(() => { expect(titles()).toEqual([left]); });
  });
});
