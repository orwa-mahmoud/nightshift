import type { AgentSession, AgentSessionsResponse, SessionAgent, TakenOutSessions } from "@contracts/agent-sessions";
import type { ProjectStorage } from "@contracts/health";
import { screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { createMemoryRouter, RouterProvider } from "react-router";
import { afterEach, describe, expect, it, vi } from "vitest";
import { stubFetch } from "../../../../test/fetch-stub";
import { renderWithProviders } from "../../../../test/render";
import { SessionsList } from "./SessionsList";
import { without } from "./sessions";
import { StorageBay } from "./StorageBay";

const GB = 1_000_000_000;
const LIST = "/list";

const session = (id: string, rest: Partial<AgentSession> = {}): AgentSession => ({
  agent: "claude", id, title: `Title of ${id}`, folder: "/w/lamp", bytes: GB, usedAt: 1_700_000_000_000, running: false, pointers: [], stays: null,
  project: { id: "p1", name: "lamp", path: "/w/lamp", gone: false, temporary: false }, ...rest,
});
const agent = (key: string, rest: Partial<SessionAgent> = {}): SessionAgent => ({ agent: key, state: "read", bytes: 0, sessions: 0, stores: [], unknown: 0, trash: true, ...rest });

const GONE = session("old", { bytes: 3 * GB, project: { id: null, name: "attic", path: "/w/attic", gone: true, temporary: false } });
const SHARED = session("tab", { agent: "cursor", bytes: null, running: null, stays: "shared" });
const LOOK: AgentSessionsResponse = {
  agents: [
    agent("claude", { bytes: 4 * GB, sessions: 2 }),
    agent("codex", { state: "changed", unknown: 4 }),
    agent("cursor", { bytes: 2 * GB, sessions: 1, stores: [{ path: "/w/state.db", bytes: 2 * GB, sessions: 1 }] }),
    agent("antigravity", { state: "notInstalled" }),
  ],
  sessions: [session("new", { running: true, stays: "running", pointers: [{ kind: "shift", projectId: "p1", id: "night", title: "Fix the lamp" }] }), GONE, SHARED],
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
    if (url.includes("/alerts/sessions?kind=largeConversation")) return Response.json({ sessions: [{ agent: "claude", id: "old" }, { agent: "claude", id: "new" }] });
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

describe("the list an alert leads to", () => {
  afterEach(() => vi.unstubAllGlobals());

  it("shows what the alert is about alone, with what can go chosen, and everything again on a click", async () => {
    open(`${LIST}?alert=largeConversation`);
    expect(await screen.findByRole("checkbox", { name: "Choose Title of old" })).toBeChecked();
    expect(screen.getByText("1 chosen, 3 GB")).toBeVisible();
    expect(screen.queryByText("Title of tab")).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Show all" }));
    expect(await screen.findByText("Title of tab")).toBeVisible();
  });
});

describe("moving sessions to the Trash", () => {
  afterEach(() => vi.unstubAllGlobals());

  const NAMED = session("named", { pointers: [{ kind: "decision", projectId: "p1", id: "d1", title: "Keep the lamp" }] });
  const PLAIN = session("plain", { bytes: 2 * GB });
  const RUNS = session("runs", { running: true, stays: "running" });

  /** The list over sessions that go as `came` says, and what was asked of the server. */
  const list = (came: TakenOutSessions, trash = true) => {
    let look: AgentSessionsResponse = { agents: [agent("claude", { bytes: 4 * GB, sessions: 3, trash })], sessions: [NAMED, PLAIN, RUNS], measured: 0, at: 1 };
    const asked: unknown[] = [];
    stubFetch(({ url, body }) => {
      if (url.endsWith("/sessions/trash")) {
        asked.push(body);
        const gone = new Set(came.moved.map(({ id }) => id));
        look = { ...look, sessions: look.sessions.filter(({ id }) => !gone.has(id)) };
        return Response.json(came);
      }
      return Response.json(url.endsWith("/control-room/sessions") ? look : { projects: [] });
    });
    renderWithProviders(<RouterProvider router={createMemoryRouter([{ path: LIST, element: <SessionsList /> }], { initialEntries: [LIST] })} />);
    return asked;
  };
  const went = ({ agent: of, id, title, bytes }: AgentSession) => ({ agent: of, id, title, bytes: bytes ?? 0 });
  const chooseAll = async () => { await userEvent.click(await screen.findByRole("checkbox", { name: "Choose all 2" })); };

  it("offers only what can go, and says why another stays", async () => {
    list({ moved: [], kept: [] });
    expect(await screen.findByRole("checkbox", { name: "Title of runs: It is running now." })).toBeDisabled();
    await userEvent.click(screen.getByText("Title of runs"));
    expect(await screen.findByTestId("session-stays")).toHaveTextContent("It is running now.");
  });

  it("asks before it, with how many, their room and what names them, and moves nothing without a yes", async () => {
    const asked = list({ moved: [went(NAMED), went(PLAIN)], kept: [] });
    await chooseAll();
    await userEvent.click(screen.getByRole("button", { name: "Move to the Trash" }));
    const question = within(await screen.findByRole("dialog", { name: "Move 2 sessions to the Trash?" }));
    expect(question.getByText("3 GB become free once you empty the Trash.")).toBeVisible();
    expect(question.getByText(/None can be resumed afterwards/)).toBeVisible();
    expect(question.getAllByTestId("named-session")).toHaveLength(1);
    expect(question.getByRole("link", { name: "Keep the lamp" })).toBeVisible();
    await userEvent.click(question.getByRole("button", { name: "Cancel" }));
    expect(asked).toEqual([]);
    await userEvent.click(screen.getByRole("button", { name: "Move to the Trash" }));
    await userEvent.click(within(await screen.findByRole("dialog")).getByRole("button", { name: "Move to the Trash" }));
    expect(await screen.findByTestId("taken-out")).toHaveTextContent("2 sessions moved to the Trash, 3 GB.");
    expect(asked).toEqual([{ sessions: [{ agent: "claude", id: "named" }, { agent: "claude", id: "plain" }], forGood: false }]);
    expect(screen.queryByText("Title of plain")).toBeNull();
    expect(screen.queryByTestId("picked")).toBeNull();
  });

  it("names one that started to run meanwhile, and says what went", async () => {
    list({ moved: [went(PLAIN)], kept: [{ agent: "claude", id: "named", title: null, why: "running" }] });
    await chooseAll();
    await userEvent.click(screen.getByRole("button", { name: "Move to the Trash" }));
    await userEvent.click(within(await screen.findByRole("dialog")).getByRole("button", { name: "Move to the Trash" }));
    expect(await screen.findByTestId("taken-out")).toHaveTextContent("1 session moved to the Trash, 2 GB.");
    expect(screen.getByTestId("kept-session")).toHaveTextContent("Title of namedIt is running now.");
  });

  it("says that it is for good where the system has no Trash", async () => {
    const asked = list({ moved: [went(PLAIN)], kept: [] }, false);
    await userEvent.click(await screen.findByRole("checkbox", { name: "Choose Title of plain" }));
    await userEvent.click(screen.getByRole("button", { name: "Delete for good" }));
    const question = within(await screen.findByRole("dialog", { name: "Delete 1 session for good?" }));
    expect(question.getByText(/There is no Trash for this/)).toBeVisible();
    await userEvent.click(question.getByRole("button", { name: "Delete for good" }));
    expect(await screen.findByTestId("taken-out")).toHaveTextContent("1 session deleted for good, 2 GB.");
    expect(asked).toEqual([{ sessions: [{ agent: "claude", id: "plain" }], forGood: true }]);
  });

  it("takes what went out of the sums at once", () => {
    const look = without({ agents: [agent("claude", { bytes: 4 * GB, sessions: 3 }), agent("codex", { bytes: GB, sessions: 1 })], sessions: [NAMED, PLAIN, RUNS], measured: 0, at: 1 }, [went(PLAIN)]);
    expect(look.sessions).toEqual([NAMED, RUNS]);
    expect(look.agents.map(({ bytes, sessions }) => [bytes, sessions])).toEqual([[2 * GB, 2], [GB, 1]]);
  });
});
