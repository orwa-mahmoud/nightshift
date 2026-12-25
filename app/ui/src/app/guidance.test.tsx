import type { Destination } from "@contracts/delegation";
import { CHAT_PATHS } from "@contracts/chat";
import { DELEGATION_PATHS, HIGHLIGHT_PARAM } from "@contracts/delegation";
import type { SettingsResponse } from "@contracts/settings";
import { DEFAULT_ATTACHMENTS, DEFAULT_CHARACTERS, DEFAULT_CHAT, DEFAULT_VOICE } from "@contracts/settings";
import { ActionCatalog } from "@shared/catalog/catalog";
import { clickCall } from "@shared/catalog/context";
import { REPRESENTATIVE_KEYS } from "@shared/delegation/guidance";
import { waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { createMemoryRouter, RouterProvider, useParams } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { agentOf, overviewOf } from "../../test/agents";
import { charactersOf } from "../../test/characters";
import { type StubRequest, stubFetch } from "../../test/fetch-stub";
import { NO_ROLES } from "../../test/plans";
import { renderWithProviders } from "../../test/render";
import { Frame } from "./frame/Frame";

const SETTINGS: SettingsResponse = {
  settings: { theme: "light", language: null, dock: { side: "bottom", visibility: "shown" }, background: "shipped", showToolCalls: true, commentKind: "note", tourSeen: true, updateChecks: true, askBefore: "writes", contextThresholds: { amber: 60, red: 80 }, models: { connections: {}, roles: {}, projects: {} }, assistantPlace: { inline: "end", inlineOffset: 20, block: "bottom", blockOffset: 20 }, colors: { primary: "indigo", secondary: "violet" }, textScale: 100, corners: "standard", density: "comfortable", contrast: "standard", motion: "system", voice: DEFAULT_VOICE, attachments: DEFAULT_ATTACHMENTS, characters: DEFAULT_CHARACTERS, chat: DEFAULT_CHAT },
  hasOwnBackground: false,
};

const json = (body: unknown, status = 200) => new Response(JSON.stringify(body), { status, headers: { "content-type": "application/json" } });

const inspection = (shiftId: string, day: string): Destination => ({
  kind: "shift",
  projectId: "p1",
  shiftId,
  title: `Failed inspection, ${day}`,
  path: `/projects/p1/shifts/${shiftId}?${new URLSearchParams({ [HIGHLIGHT_PARAM]: `shift:${shiftId}` }).toString()}`,
  at: "2026-12-12T09:00:00Z",
  matched: ["failed", "inspection"],
});
const MONDAY = inspection("r-mon", "Monday");
const TUESDAY = inspection("r-tue", "Tuesday");

/** A shift's page, with what a destination's highlight names. */
const ShiftStub = () => {
  const { shiftId = "" } = useParams();
  return <div data-guide-target={`shift:${shiftId}`}>Shift {shiftId}</div>;
};

/** Answers a find with what the test says, when the test says. */
let answerFind: (request: string) => Promise<Response>;
let sent: StubRequest[];
/** The shifts at work now, by id. */
let live: string[];

const openWindow = (initial = "/") => {
  const catalog = new ActionCatalog();
  const router = createMemoryRouter(
    [
      {
        element: <Frame />,
        children: [
          { path: "/", element: <p>Projects page</p> },
          { path: "/settings", element: <p>Settings page</p> },
          { path: "/projects/:projectId", element: <p>Project page</p> },
          { path: "/projects/:projectId/shifts/:shiftId", element: <ShiftStub /> },
          { path: "/projects/:projectId/shifts/:shiftId/floor", element: <p>Replay</p> },
        ],
      },
    ],
    { initialEntries: [initial] },
  );
  const view = renderWithProviders(<RouterProvider router={router} />, { catalog });
  return { catalog, router, view: within(view.container), container: view.container };
};

type Window = ReturnType<typeof openWindow>;

const settled = async (window: Window) => {
  await window.view.findByText("Projects page");
  // The window's revision counts the settings too, so they are in before anything is asked.
  await waitFor(() => { expect(window.catalog.state().theme).toBe("light"); });
};

const DISPATCHING = [REPRESENTATIVE_KEYS.conversation, REPRESENTATIVE_KEYS.relay, REPRESENTATIVE_KEYS.convene, REPRESENTATIVE_KEYS.join, REPRESENTATIVE_KEYS.prepare, REPRESENTATIVE_KEYS.startShift, REPRESENTATIVE_KEYS.stopShift];
/** What only reads or leads somewhere, which a shift that is over is asked for too. */
const READING = [REPRESENTATIVE_KEYS.find, REPRESENTATIVE_KEYS.go, REPRESENTATIVE_KEYS.progress, REPRESENTATIVE_KEYS.report];

describe("finding a place and going there", () => {
  beforeEach(() => {
    sent = [];
    live = [];
    answerFind = () => Promise.resolve(json({ destinations: [MONDAY, TUESDAY] }));
    stubFetch((request) => {
      const { url, method } = request;
      // What the screen tells the server it offers is not work the test looks for.
      if (method === "PUT" && url === CHAT_PATHS.catalogEntries) return new Response(null, { status: 204 });
      if (method !== "GET") {
        sent.push(request);
        if (url === "/api/projects/p1/shifts") return json({ outcome: "started", shiftId: "r-new" });
        if (url === CHAT_PATHS.sessions) return json({ id: "s-plan" });
        if (url === CHAT_PATHS.messages("s-plan")) return json({ queued: false });
        return new Response(null, { status: 204 });
      }
      if (url.startsWith(`${DELEGATION_PATHS.find}?`)) return answerFind(new URL(url, "http://localhost").searchParams.get("q") ?? "");
      if (url.includes("/api/settings")) return json(SETTINGS);
      if (url === "/api/chat/sessions") return json({ hosts: ["claude"], sessions: [] });
      if (url === "/api/agents") return json(overviewOf(["claude"]));
      if (url === "/api/agents/claude") return json(agentOf("claude", ["opus"]));
      if (url === "/api/characters") return json(charactersOf([]));
      if (url === "/api/projects") return json({ listPath: "/list", projects: [{ id: "p1", name: "harbor", path: "/work/harbor", state: "ready" }] });
      if (url === "/api/projects/p1/plans/inspection") return json({ plan: { key: "inspection", name: "Inspection", team: { coordinator: { host: "codex", model: "gpt-5" }, builders: null }, roles: NO_ROLES, items: [] } });
      if (url === "/api/projects/p1/plans/inspection/start-options") return json({ branch: "main", branches: ["main"], settings: [], coordinator: { host: "claude", model: "", effort: "" }, planRoomOpen: false, changed: [] });
      if (url === "/api/projects/p1/shifts") return json({ shifts: live.map((id) => ({ id, title: `Shift ${id}`, state: "armed", role: "coordinator" })) });
      return json({ error: "not-found" }, 404);
    });
  });

  afterEach(() => vi.unstubAllGlobals());

  it("takes one window to a link and highlights it, keeps the unsent message and leaves another window where it is", async () => {
    const first = openWindow();
    const second = openWindow();
    await settled(first);
    await settled(second);
    await userEvent.click(await first.view.findByRole("button", { name: "Open the assistant" }));
    await userEvent.type(await first.view.findByRole("textbox", { name: "Write a message" }), "half a thought");
    const receipt = await first.catalog.execute({ key: REPRESENTATIVE_KEYS.go, args: { path: TUESDAY.path }, idempotencyKey: "go-tuesday" });
    expect(receipt.status).toBe("executed");
    expect(first.router.state.location.pathname).toBe("/projects/p1/shifts/r-tue");
    await waitFor(() => { expect(first.view.getByText("Shift r-tue")).toHaveAttribute("data-guided", "true"); });
    expect(first.view.getByRole("textbox", { name: "Write a message" })).toHaveValue("half a thought");
    expect(second.router.state.location.pathname).toBe("/");
  });

  it("shows a place again when the person is sent to it a second time", async () => {
    const window = openWindow();
    await settled(window);
    const go = (idempotencyKey: string) => window.catalog.execute({ key: REPRESENTATIVE_KEYS.go, args: { path: TUESDAY.path }, idempotencyKey });
    await go("go-once");
    const place = await window.view.findByText("Shift r-tue");
    await waitFor(() => { expect(place).toHaveAttribute("data-guided", "true"); });
    const scrolled = vi.spyOn(place, "scrollIntoView");
    await go("go-again");
    await waitFor(() => { expect(scrolled).toHaveBeenCalledOnce(); });
  });

  it("offers nothing that dispatches work on a replay, and still reads, finds and goes there", async () => {
    const window = openWindow("/projects/p1/shifts/r-mon/floor");
    await window.view.findByText("Replay");
    const keys = window.catalog.list().map((entry) => entry.key);
    for (const key of DISPATCHING) expect(keys).not.toContain(key);
    expect(keys).toEqual(expect.arrayContaining(READING));
    const receipt = await window.catalog.execute({ key: REPRESENTATIVE_KEYS.startShift, args: { projectId: "p1", planKey: "plan", branch: "main", host: "claude" }, idempotencyKey: "replay-start" });
    expect(receipt).toMatchObject({ status: "rejected", reason: "not-available" });
    expect(sent).toEqual([]);
  });

  it("keeps every representative action at hand with the assistant never opened", async () => {
    const window = openWindow();
    await settled(window);
    expect(window.view.queryByTestId("chat-panel")).toBeNull();
    const keys = window.catalog.list().map((entry) => entry.key);
    expect(keys).toEqual(expect.arrayContaining([...DISPATCHING, ...READING]));
    const receipt = await window.catalog.execute(clickCall(REPRESENTATIVE_KEYS.startShift, { projectId: "p1", planKey: "inspection", branch: "nightly", host: "claude" }));
    expect(receipt).toMatchObject({ status: "executed", result: { shiftId: "r-new" } });
    expect(sent).toEqual([expect.objectContaining({ url: "/api/projects/p1/shifts", method: "POST", body: { plan: "inspection", host: "claude", background: true, branch: "nightly" } })]);
    expect(window.router.state.location.pathname).toBe("/projects/p1/shifts/r-new");
  });

  it("starts a plan on the agent it names when the person names none, and goes to the live shift", async () => {
    const window = openWindow();
    await settled(window);
    const receipt = await window.catalog.execute(clickCall(REPRESENTATIVE_KEYS.startShift, { projectId: "p1", planKey: "inspection" }));
    expect(receipt).toMatchObject({ status: "executed", result: { shiftId: "r-new", floor: "/projects/p1/shifts/r-new/floor" } });
    expect(sent[0]?.body).toEqual({ plan: "inspection", host: "codex", model: "gpt-5", background: true });
    expect(window.router.state.location.pathname).toBe("/projects/p1/shifts/r-new");
  });

  it("refuses a model with no agent to run it, rather than starting on another one", async () => {
    const window = openWindow();
    await settled(window);
    const receipt = await window.catalog.execute(clickCall(REPRESENTATIVE_KEYS.startShift, { projectId: "p1", planKey: "inspection", model: "opus" }));
    expect(receipt).toMatchObject({ status: "failed", detail: expect.stringContaining("model needs host") as unknown });
    expect(sent).toEqual([]);
  });

  it("goes between a live shift's list and its Floor from any page, and moves nothing when several are live", async () => {
    const window = openWindow();
    await settled(window);
    const show = (args: Record<string, string>) => window.catalog.execute(clickCall(REPRESENTATIVE_KEYS.showShift, args));
    live = ["r-a", "r-b"];
    expect(await show({ view: "floor" })).toMatchObject({ status: "executed", result: { shown: null, live: [{ project: "harbor", title: "Shift r-a", link: "/projects/p1/shifts/r-a/floor" }, { title: "Shift r-b" }] } });
    expect(window.router.state.location.pathname).toBe("/");
    // A project that is not on the list is refused with the ones that are, never answered as one with nothing live.
    expect(await show({ view: "floor", projectId: "gone" })).toMatchObject({ detail: "there is no project named gone; there are p1 (harbor)" });
    live = ["r-a"];
    await show({ view: "floor" });
    expect(window.router.state.location.pathname).toBe("/projects/p1/shifts/r-a/floor");
    live = ["r-a", "r-b"];
    // A project nobody has is never read as one where nothing runs.
    expect(await show({ view: "list", projectId: "p9" })).toMatchObject({ status: "failed", detail: expect.stringContaining("p1 (harbor)") as unknown });
    // The shift on the page is the one meant, however many are live.
    await show({ view: "list" });
    expect(window.router.state.location.pathname).toBe("/projects/p1/shifts/r-a");
  });

  it("prepares a plan for the person to review and starts no shift", async () => {
    const window = openWindow();
    await settled(window);
    const receipt = await window.catalog.execute(clickCall(REPRESENTATIVE_KEYS.prepare, { projectId: "p1", host: "claude", instructions: "Plan the harbor inspection" }));
    expect(receipt).toMatchObject({ status: "executed", result: { sessionId: "s-plan" } });
    expect(sent.map((request) => request.url)).toEqual([CHAT_PATHS.sessions, CHAT_PATHS.messages("s-plan")]);
    expect(sent[0]).toMatchObject({ method: "POST", body: { host: "claude", purpose: "plan", projectId: "p1" } });
    expect(sent[1]).toMatchObject({ body: { text: "Plan the harbor inspection" } });
  });

  it("finds nothing for a record that is not there and leaves the window where it is", async () => {
    answerFind = () => Promise.resolve(json({ destinations: [] }));
    const window = openWindow();
    await settled(window);
    const before = window.catalog.state();
    const receipt = await window.catalog.execute(clickCall(REPRESENTATIVE_KEYS.find, { request: "the lighthouse keeper's shift" }));
    expect(receipt).toMatchObject({ status: "executed", result: { destinations: [] } });
    expect(window.catalog.state().path).toBe(before.path);
    expect(window.view.getByText("Projects page")).toBeTruthy();
  });
});
