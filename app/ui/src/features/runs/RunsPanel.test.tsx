import type { RunSummary, RunsResponse } from "@contracts/runs";
import { RUN_PLACES, RUN_ROLES, RUN_STATES } from "@contracts/runs";
import { ERROR_CODES, HTTP_STATUS } from "@contracts/api";
import { QUERY_KEYS } from "@core/constants";
import { useQueryClient } from "@tanstack/react-query";
import { screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { renderWithProviders } from "../../../test/render";
import { stubFetch } from "../../../test/fetch-stub";
import { RunsPanel } from "./RunsPanel";

const SHIFT: RunSummary = {
  id: "tidy-logs",
  place: RUN_PLACES.live,
  archive: null,
  filedOn: null,
  role: RUN_ROLES.shift,
  lane: null,
  parentId: null,
  itemId: null,
  state: RUN_STATES.ended,
  title: "Tidy the logs",
  open: 0,
  ticked: 2,
  stopped: 0,
  openItemId: null,
  tokens: { input: 500, cacheWrite: 0, cacheRead: 0, output: 200, reasoning: 0 },
  models: [{ host: "claude", model: "claude-opus-5-5" }],
  time: { workingSeconds: 1800, pausedSeconds: 0 },
};

const HELPER: RunSummary = {
  ...SHIFT,
  id: "tidy-logs-helper-t1dy",
  role: RUN_ROLES.helper,
  parentId: "tidy-logs",
  itemId: "t1dy",
  title: "Drop empty log lines.",
  models: [{ host: "cursor", model: "composer-2" }],
};

const REVIEW: RunSummary = { ...HELPER, id: "tidy-logs-review-t1dy", role: RUN_ROLES.review, title: "Review the dropped lines." };

const RefreshRuns = () => {
  const queryClient = useQueryClient();
  return <button type="button" onClick={() => void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.runs("p1") })}>Refresh runs</button>;
};

describe("a project's runs", () => {
  beforeEach(() => {
    const listed: RunsResponse = { projectId: "p1", runs: [SHIFT, HELPER, REVIEW] };
    stubFetch(() => new Response(JSON.stringify(listed), { status: 200 }));
  });

  afterEach(() => vi.unstubAllGlobals());

  it("lists each shift once, and leaves its helpers and reviewers to the shift's own page", async () => {
    renderWithProviders(
      <MemoryRouter>
        <RunsPanel projectId="p1" />
      </MemoryRouter>,
    );
    const cards = await screen.findAllByTestId("run-card");
    expect(cards.map((card) => within(card).getByText(/Tidy the logs|Drop empty log lines\.|Review the dropped lines\./).textContent)).toEqual(["Tidy the logs"]);
  });

  it("keeps the loaded runs visible through a failed refresh and retries from the banner", async () => {
    let refreshFailed = false;
    let listed: RunsResponse = { projectId: "p1", runs: [SHIFT] };
    stubFetch(() => refreshFailed
      ? new Response(JSON.stringify({ error: ERROR_CODES.internal }), { status: HTTP_STATUS.internalError })
      : Response.json(listed));
    renderWithProviders(
      <MemoryRouter>
        <RunsPanel projectId="p1" />
        <RefreshRuns />
      </MemoryRouter>,
    );

    const card = await screen.findByTestId("run-card");
    refreshFailed = true;
    await userEvent.click(screen.getByRole("button", { name: "Refresh runs" }));
    const alert = await screen.findByRole("alert");
    expect(screen.getByTestId("run-card")).toBe(card);

    refreshFailed = false;
    listed = { projectId: "p1", runs: [{ ...SHIFT, title: "Tidy the archived logs" }] };
    await userEvent.click(within(alert).getByRole("button", { name: "Try again" }));
    expect(await screen.findByText("Tidy the archived logs")).toBeInTheDocument();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  it("puts the live shift first and the filed ones newest first, whatever order the server sends", async () => {
    const filed = (id: string, filedOn: string): RunSummary => ({ ...SHIFT, id, title: id, place: RUN_PLACES.filed, archive: id, filedOn });
    const listed: RunsResponse = { projectId: "p1", runs: [filed("older", "2026-11-28"), filed("newer", "2026-12-13"), { ...SHIFT, id: "tonight", title: "tonight", state: RUN_STATES.armed }] };
    stubFetch(() => new Response(JSON.stringify(listed), { status: 200 }));
    renderWithProviders(
      <MemoryRouter>
        <RunsPanel projectId="p1" />
      </MemoryRouter>,
    );
    const cards = await screen.findAllByTestId("run-card");
    expect(cards.map((card) => within(card).getByText(/^(older|newer|tonight)$/).textContent)).toEqual(["tonight", "newer", "older"]);
    const [, newer] = cards;
    expect(newer).toBeDefined();
    if (newer !== undefined) expect(within(newer).getByText("Dec 13, 2026")).toBeInTheDocument();
  });

  it("says an ended run is not filed yet, and that a run with no token record recorded none", async () => {
    const listed: RunsResponse = { projectId: "p1", runs: [{ ...SHIFT, tokens: { input: 0, cacheWrite: 0, cacheRead: 0, output: 0, reasoning: 0 } }] };
    stubFetch(() => new Response(JSON.stringify(listed), { status: 200 }));
    renderWithProviders(
      <MemoryRouter>
        <RunsPanel projectId="p1" />
      </MemoryRouter>,
    );
    const card = within(await screen.findByTestId("run-card"));
    expect(card.getByText("Not filed yet")).toBeInTheDocument();
    expect(card.getByText("30 min working · tokens not recorded")).toBeInTheDocument();
  });
});
