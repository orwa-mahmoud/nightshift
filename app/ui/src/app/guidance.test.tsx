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
import { renderWithProviders } from "../../test/render";
import { Frame } from "./frame/Frame";

const SETTINGS: SettingsResponse = {
  settings: { theme: "light", language: null, dock: { side: "bottom", visibility: "shown" }, background: "shipped", toolDensity: "list", commentKind: "note", tourSeen: true, contextThresholds: { amber: 60, red: 80 }, models: { connections: {}, roles: {}, projects: {} }, assistantPlace: { inline: "end", inlineOffset: 20, block: "bottom", blockOffset: 20 }, colors: { primary: "indigo", secondary: "violet" }, textScale: 100, corners: "standard", density: "comfortable", contrast: "standard", motion: "system", voice: DEFAULT_VOICE, attachments: DEFAULT_ATTACHMENTS, characters: DEFAULT_CHARACTERS, chat: DEFAULT_CHAT },
  hasOwnBackground: false,
};

const json = (body: unknown, status = 200) => new Response(JSON.stringify(body), { status, headers: { "content-type": "application/json" } });

const inspection = (runId: string, day: string): Destination => ({
  kind: "run",
  projectId: "p1",
  runId,
  title: `Failed inspection, ${day}`,
  path: `/projects/p1/runs/${runId}?${new URLSearchParams({ [HIGHLIGHT_PARAM]: `run:${runId}` }).toString()}`,
  at: "2026-12-12T09:00:00Z",
  matched: ["failed", "inspection"],
});
const MONDAY = inspection("r-mon", "Monday");
const TUESDAY = inspection("r-tue", "Tuesday");

/** A run's page, with what a destination's highlight names. */
const RunStub = () => {
  const { runId = "" } = useParams();
  return <div data-guide-target={`run:${runId}`}>Run {runId}</div>;
};

/** Answers a find with what the test says, when the test says. */
let answerFind: (request: string) => Promise<Response>;
let sent: StubRequest[];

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
          { path: "/projects/:projectId/runs/:runId", element: <RunStub /> },
          { path: "/projects/:projectId/runs/:runId/floor", element: <p>Replay</p> },
        ],
      },
    ],
    { initialEntries: [initial] },
  );
  const view = renderWithProviders(<RouterProvider router={router} />, { catalog });
  return { catalog, router, view: within(view.container), container: view.container };
};

type Window = ReturnType<typeof openWindow>;

/** Opens the assistant and its search, with a message written and not sent. */
const openSearch = async (window: Window, draft: string) => {
  await userEvent.click(await window.view.findByRole("button", { name: "Open the assistant" }));
  const composer = await window.view.findByRole("textbox", { name: "Write a message" });
  if (draft !== "") await userEvent.type(composer, draft);
  await userEvent.click(window.view.getByRole("button", { name: "Find a place" }));
  await userEvent.type(await window.view.findByRole("textbox", { name: "Find a place" }), "yesterday's failed inspection");
};

const settled = async (window: Window) => {
  await window.view.findByText("Projects page");
  // The window's revision counts the settings too, so they are in before anything is asked.
  await waitFor(() => { expect(window.catalog.state().theme).toBe("light"); });
};

const DISPATCHING = [REPRESENTATIVE_KEYS.conversation, REPRESENTATIVE_KEYS.relay, REPRESENTATIVE_KEYS.convene, REPRESENTATIVE_KEYS.join, REPRESENTATIVE_KEYS.prepare, REPRESENTATIVE_KEYS.progress, REPRESENTATIVE_KEYS.startRun, REPRESENTATIVE_KEYS.report, REPRESENTATIVE_KEYS.stopRun];

describe("finding and guided navigation", () => {
  beforeEach(() => {
    sent = [];
    answerFind = () => Promise.resolve(json({ destinations: [MONDAY, TUESDAY] }));
    stubFetch((request) => {
      const { url, method } = request;
      // What the screen tells the server it offers is not work the test looks for.
      if (method === "PUT" && url === CHAT_PATHS.catalogEntries) return new Response(null, { status: 204 });
      if (method !== "GET") {
        sent.push(request);
        if (url === "/api/projects/p1/runs") return json({ outcome: "started", runId: "r-new" });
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
      return json({ error: "not-found" }, 404);
    });
  });

  afterEach(() => vi.unstubAllGlobals());

  it("shows each of several similar runs, takes the window to the chosen one and highlights it, and keeps the unsent message", async () => {
    const window = openWindow();
    await settled(window);
    await openSearch(window, "half a thought");
    await userEvent.click(window.view.getByRole("button", { name: "Find" }));
    const matches = await window.view.findAllByTestId("guidance-match");
    expect(matches.map((match) => match.textContent)).toEqual([expect.stringContaining("Monday"), expect.stringContaining("Tuesday")]);
    // Two places match, so nothing moves until the person picks one.
    expect(window.router.state.location.pathname).toBe("/");

    await userEvent.click(window.view.getByRole("button", { name: "Take me to Failed inspection, Tuesday" }));
    await waitFor(() => { expect(window.view.getByTestId("guide-status")).toHaveAttribute("data-arrived", "true"); });
    expect(window.router.state.location.pathname).toBe("/projects/p1/runs/r-tue");
    await waitFor(() => { expect(window.view.getByText("Run r-tue")).toHaveAttribute("data-guided", "true"); });
    expect(window.view.getByRole("textbox", { name: "Write a message" })).toHaveValue("half a thought");

    // Back retraces the guide's own steps, through the browser's history.
    await userEvent.click(window.view.getByRole("button", { name: "Back" }));
    await waitFor(() => { expect(window.router.state.location.pathname).toBe("/projects/p1"); });
    expect(window.view.getByRole("textbox", { name: "Write a message" })).toHaveValue("half a thought");
  });

  it("shows the closest ten places first, and ten more on each ask", async () => {
    answerFind = () => Promise.resolve(json({ destinations: Array.from({ length: 25 }, (_, index) => inspection(`r-${String(index)}`, `day ${String(index)}`)) }));
    const window = openWindow();
    await settled(window);
    await openSearch(window, "");
    await userEvent.click(window.view.getByRole("button", { name: "Find" }));
    expect(await window.view.findAllByTestId("guidance-match")).toHaveLength(10);
    expect(window.view.getByText("25 places match. Pick the one you mean.")).toBeInTheDocument();
    await userEvent.click(window.view.getByRole("button", { name: "Show 10 more" }));
    expect(window.view.getAllByTestId("guidance-match")).toHaveLength(20);
    await userEvent.click(window.view.getByRole("button", { name: "Show 5 more" }));
    expect(window.view.getAllByTestId("guidance-match")).toHaveLength(25);
    expect(window.view.queryByRole("button", { name: /^Show \d+ more$/ })).toBeNull();
  });

  it("never moves the window for an answer that arrives after the person moved", async () => {
    let arrive: (response: Response) => void = () => undefined;
    answerFind = () => new Promise((resolve) => { arrive = resolve; });
    const window = openWindow();
    await settled(window);
    await openSearch(window, "");
    await userEvent.click(window.view.getByRole("button", { name: "Find" }));
    await userEvent.click(window.view.getByRole("link", { name: "Settings" }));
    await window.view.findByText("Settings page");

    arrive(json({ destinations: [TUESDAY] }));
    await window.view.findByTestId("guide-ended");
    expect(window.view.getByTestId("guide-ended")).toHaveTextContent("You moved on since asking");
    expect(window.router.state.location.pathname).toBe("/settings");
    // The match stays offered, for the person to go to if they still want.
    expect(window.view.getByTestId("guidance-match")).toHaveTextContent("Tuesday");
  });

  it("guides one window and leaves another where it is", async () => {
    answerFind = () => Promise.resolve(json({ destinations: [MONDAY] }));
    const first = openWindow();
    const second = openWindow();
    await settled(first);
    await settled(second);
    const before = second.catalog.state().revision;
    await openSearch(first, "");
    await userEvent.click(first.view.getByRole("button", { name: "Find" }));
    await waitFor(() => { expect(first.router.state.location.pathname).toBe("/projects/p1/runs/r-mon"); });
    expect(second.router.state.location.pathname).toBe("/");
    expect(second.catalog.state().revision).toBe(before);
    expect(second.view.queryByTestId("chat-panel")).toBeNull();
  });

  it("offers nothing that dispatches work on a replay, and still finds and guides there", async () => {
    const window = openWindow("/projects/p1/runs/r-mon/floor");
    await window.view.findByText("Replay");
    const keys = window.catalog.list().map((entry) => entry.key);
    for (const key of DISPATCHING) expect(keys).not.toContain(key);
    expect(keys).toEqual(expect.arrayContaining([REPRESENTATIVE_KEYS.find, REPRESENTATIVE_KEYS.go]));
    const receipt = await window.catalog.execute({ key: REPRESENTATIVE_KEYS.startRun, args: { projectId: "p1", planKey: "plan", branch: "main", host: "claude" }, idempotencyKey: "replay-start" });
    expect(receipt).toMatchObject({ status: "rejected", reason: "not-available" });
    expect(sent).toEqual([]);
  });

  it("keeps every representative action at hand with the assistant never opened", async () => {
    const window = openWindow();
    await settled(window);
    expect(window.view.queryByTestId("chat-panel")).toBeNull();
    const keys = window.catalog.list().map((entry) => entry.key);
    expect(keys).toEqual(expect.arrayContaining([...DISPATCHING, REPRESENTATIVE_KEYS.find, REPRESENTATIVE_KEYS.go]));
    const receipt = await window.catalog.execute(clickCall(REPRESENTATIVE_KEYS.startRun, { projectId: "p1", planKey: "inspection", branch: "nightly", host: "claude" }));
    expect(receipt).toMatchObject({ status: "executed", result: { runId: "r-new" } });
    expect(sent).toEqual([expect.objectContaining({ url: "/api/projects/p1/runs", method: "POST", body: { plan: "inspection", host: "claude", background: true, branch: "nightly" } })]);
  });

  it("prepares a plan for the person to review and starts no run", async () => {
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
    const receipt = await window.catalog.execute(clickCall(REPRESENTATIVE_KEYS.find, { request: "the lighthouse keeper's run" }));
    expect(receipt).toMatchObject({ status: "executed", result: { destinations: [] } });
    expect(window.catalog.state().path).toBe(before.path);
    expect(window.view.getByText("Projects page")).toBeTruthy();
  });
});
