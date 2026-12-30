import type { ShiftSummary, ShiftsResponse } from "@contracts/shifts";
import { AGENT_ROLES, PAUSE_REASONS, SHIFT_PLACES, SHIFT_STATES } from "@contracts/shifts";
import { LEAVE_REASONS, TIMELINE_KINDS } from "@contracts/timeline";
import { ERROR_CODES, HTTP_STATUS } from "@contracts/api";
import { QUERY_KEYS } from "@core/constants";
import { useQueryClient } from "@tanstack/react-query";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { renderWithProviders } from "../../../test/render";
import { stubFetch } from "../../../test/fetch-stub";
import { ShiftsPanel } from "./ShiftsPanel";

const SHIFT: ShiftSummary = {
  id: "tidy-logs",
  place: SHIFT_PLACES.live,
  archive: null,
  filedOn: null,
  role: AGENT_ROLES.coordinator,
  number: null,
  parentId: null,
  itemId: null,
  state: SHIFT_STATES.ended,
  title: "Tidy the logs",
  open: 0,
  ticked: 2,
  stopped: 0,
  closed: 0,
  openItemId: null,
  tokens: { input: 500, cacheWrite: 0, cacheRead: 0, output: 200, reasoning: 0 },
  models: [{ host: "claude", connection: null, model: "claude-opus-5-5" }],
  time: { workingSeconds: 1800, pausedSeconds: 0 }, itemTitles: [], pause: null, leaves: null,
};

const BUILDER: ShiftSummary = {
  ...SHIFT,
  id: "tidy-logs-builder-t1dy",
  role: AGENT_ROLES.builder,
  parentId: "tidy-logs",
  itemId: "t1dy",
  title: "Drop empty log lines.",
  models: [{ host: "cursor", connection: null, model: "composer-2" }],
};

const REVIEW: ShiftSummary = { ...BUILDER, id: "tidy-logs-review-t1dy", role: AGENT_ROLES.reviewer, title: "Review the dropped lines." };

const RefreshShifts = () => {
  const queryClient = useQueryClient();
  return <button type="button" onClick={() => void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.shifts("p1") })}>Refresh shifts</button>;
};

describe("a project's shifts", () => {
  beforeEach(() => {
    const listed: ShiftsResponse = { projectId: "p1", shifts: [SHIFT, BUILDER, REVIEW] };
    stubFetch(() => new Response(JSON.stringify(listed), { status: 200 }));
  });

  afterEach(() => vi.unstubAllGlobals());

  it("lists each shift once, and leaves its agents to the shift's own page", async () => {
    renderWithProviders(
      <MemoryRouter>
        <ShiftsPanel projectId="p1" />
      </MemoryRouter>,
    );
    const cards = await screen.findAllByTestId("shift-card");
    expect(cards.map((card) => within(card).getByText(/Tidy the logs|Drop empty log lines\.|Review the dropped lines\./).textContent)).toEqual(["Tidy the logs"]);
  });

  it("keeps the loaded shifts visible through a failed refresh and retries from the banner", async () => {
    let refreshFailed = false;
    let listed: ShiftsResponse = { projectId: "p1", shifts: [SHIFT] };
    stubFetch(() => refreshFailed
      ? new Response(JSON.stringify({ error: ERROR_CODES.internal }), { status: HTTP_STATUS.internalError })
      : Response.json(listed));
    renderWithProviders(
      <MemoryRouter>
        <ShiftsPanel projectId="p1" />
        <RefreshShifts />
      </MemoryRouter>,
    );

    const card = await screen.findByTestId("shift-card");
    refreshFailed = true;
    await userEvent.click(screen.getByRole("button", { name: "Refresh shifts" }));
    const alert = await screen.findByRole("alert");
    expect(screen.getByTestId("shift-card")).toBe(card);

    refreshFailed = false;
    listed = { projectId: "p1", shifts: [{ ...SHIFT, title: "Tidy the archived logs" }] };
    await userEvent.click(within(alert).getByRole("button", { name: "Try again" }));
    expect(await screen.findByText("Tidy the archived logs")).toBeInTheDocument();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  it("lists running, paused and finished shifts in that order, says why one is paused and who works on another, and leaves filed ones to the Archive", async () => {
    const pause = { from: "2026-12-19T21:40:00Z", to: null, why: PAUSE_REASONS.deadline, said: null };
    const listed: ShiftsResponse = {
      projectId: "p1",
      shifts: [
        { ...SHIFT, id: "filed", title: "filed", place: SHIFT_PLACES.filed, archive: "filed", filedOn: "2026-12-13" },
        { ...SHIFT, id: "done", title: "done" },
        { ...SHIFT, id: "halted", title: "halted", state: SHIFT_STATES.stopped, open: 1, pause },
        { ...SHIFT, id: "tonight", title: "tonight", state: SHIFT_STATES.armed, open: 1 },
      ],
    };
    const joined = (role: "builder" | "judge", number: number | null, itemId: string) => ({ id: `${role}${String(number)}${itemId}`, kind: TIMELINE_KINDS.agentJoined, at: "2026-12-20T01:00:00Z", itemId, decisionId: null, title: null, role, number, failed: false, left: null, said: null });
    const timeline = { projectId: "p1", shiftId: "tonight", events: [joined("builder", null, "aa11"), joined("judge", 1, "bb22"), joined("judge", 2, "bb22")], decisions: { parked: 0, answered: 0 }, after: {}, seats: [], records: [] };
    stubFetch(({ url }) => Response.json(url.endsWith("/shifts/tonight/timeline") ? timeline : listed));
    renderWithProviders(
      <MemoryRouter>
        <ShiftsPanel projectId="p1" />
      </MemoryRouter>,
    );
    const cards = await screen.findAllByTestId("shift-card");
    expect(cards.map((card) => card.getAttribute("data-shift"))).toEqual(["tonight", "halted", "done"]);
    expect(screen.getByTestId("pause-line")).toHaveTextContent("Its deadline passed.");
    const now = await screen.findByTestId("agents-at-work");
    expect(now).toHaveTextContent("4 agents working now");
    expect(within(now).getAllByRole("listitem").map((role) => role.textContent)).toEqual(["1 Coordinator", "1 Builder", "2 Judges"]);
  });

  it("says on a shift's card what waits for the person, follows it once it is settled, and says nothing where nothing waits", async () => {
    let waits: ShiftSummary["waits"] = { decisions: 3, findings: 1 };
    stubFetch(({ url }) => {
      const shifts = [{ ...SHIFT, id: "asks", ...(waits === undefined ? {} : { waits }) }, { ...SHIFT, id: "quiet" }];
      return Response.json(url.endsWith("/shifts") ? { projectId: "p1", shifts } : {});
    });
    renderWithProviders(
      <MemoryRouter>
        <ShiftsPanel projectId="p1" />
        <RefreshShifts />
      </MemoryRouter>,
    );
    // One card alone says so.
    const said = await screen.findByTestId("shift-waits");
    expect(said.closest("[data-shift]")).toHaveAttribute("data-shift", "asks");
    expect(within(said).getByText("3 decisions wait for you")).toBeInTheDocument();
    expect(within(said).getByText("1 open finding")).toBeInTheDocument();
    waits = { decisions: 0, findings: 1 };
    await userEvent.click(screen.getByRole("button", { name: "Refresh shifts" }));
    await waitFor(() => { expect(screen.queryByText(/wait for you/)).not.toBeInTheDocument(); });
    expect(screen.getByText("1 open finding")).toBeInTheDocument();
    waits = undefined;
    await userEvent.click(screen.getByRole("button", { name: "Refresh shifts" }));
    await waitFor(() => { expect(screen.queryByTestId("shift-waits")).not.toBeInTheDocument(); });
  });

  it("finds a shift by the standing it shows: one nobody works on is not among the running ones", async () => {
    const listed: ShiftsResponse = {
      projectId: "p1",
      shifts: [
        { ...SHIFT, id: "reset", title: "reset", state: SHIFT_STATES.notArmed, open: 1, ticked: 1 },
        { ...SHIFT, id: "deserted", title: "deserted", state: SHIFT_STATES.armed, gone: LEAVE_REASONS.crashed, open: 1 },
        { ...SHIFT, id: "tonight", title: "tonight", state: SHIFT_STATES.armed, open: 1 },
      ],
    };
    const quiet = (shiftId: string) => ({ projectId: "p1", shiftId, events: [], decisions: { parked: 0, answered: 0 }, after: {}, seats: [], records: [] });
    stubFetch(({ url }) => Response.json(url.endsWith("/timeline") ? quiet(url.split("/").at(-2) ?? "") : listed));
    renderWithProviders(
      <MemoryRouter>
        <ShiftsPanel projectId="p1" />
      </MemoryRouter>,
    );
    const shown = () => screen.getAllByTestId("shift-card").map((card) => card.getAttribute("data-shift"));
    const standsAs = async (standing: string) => {
      await userEvent.click(await screen.findByRole("button", { name: "Filter" }));
      await userEvent.click(await screen.findByRole("menuitem", { name: standing }));
    };
    await screen.findAllByTestId("shift-card");
    await standsAs("Nobody at work");
    await waitFor(() => { expect(shown()).toEqual(["deserted"]); });
    await standsAs("Paused");
    await waitFor(() => { expect(shown()).toEqual(["reset"]); });
    await userEvent.click(within(screen.getByRole("region", { name: "Active filters" })).getByRole("button", { name: /^Clear (?!all)/ }));
    await waitFor(() => { expect(shown()).toHaveLength(3); });
    expect(screen.queryByRole("region", { name: "Active filters" })).toBeNull();
    await standsAs("Paused");
    await waitFor(() => { expect(shown()).toEqual(["reset"]); });
    await standsAs("Clear");
    await waitFor(() => { expect(shown()).toHaveLength(3); });
  });

  it("says from when to when a shift ran and how long that took, up to now while it runs", async () => {
    const dates = { startedAt: "2026-12-18T20:00:00Z", lastActiveAt: "2026-12-19T06:00:00Z" };
    const listed: ShiftsResponse = {
      projectId: "p1",
      shifts: [
        { ...SHIFT, ...dates, id: "tonight", title: "tonight", state: SHIFT_STATES.armed, open: 1 },
        { ...SHIFT, ...dates, id: "halted", title: "halted", state: SHIFT_STATES.stopped, open: 1 },
        { ...SHIFT, id: "waiting", title: "waiting", state: SHIFT_STATES.notArmed, open: 1, ticked: 0 },
        { ...SHIFT, ...dates, id: "done", title: "done" },
      ],
    };
    const quiet = { projectId: "p1", shiftId: "tonight", events: [], decisions: { parked: 0, answered: 0 }, after: {}, seats: [], records: [] };
    stubFetch(({ url }) => Response.json(url.endsWith("/timeline") ? quiet : listed));
    renderWithProviders(
      <MemoryRouter>
        <ShiftsPanel projectId="p1" />
      </MemoryRouter>,
    );
    const cards = await screen.findAllByTestId("shift-card");
    const said = new Map(cards.map((card) => [card.getAttribute("data-shift"), within(card).queryByTestId("shift-times")?.textContent ?? ""]));
    expect(said.get("tonight")).toMatch(/Created.*Dec 1[89].*Duration\d+/);
    expect(said.get("tonight")).not.toMatch(/Updated/);
    expect(said.get("halted")).toMatch(/Created.*Dec 1[89].*Updated.*Dec 19.*Duration10\D/);
    expect(said.get("done")).toMatch(/Created.*Dec 1[89].*Updated.*Dec 19.*Duration10\D/);
    expect(said.get("waiting")).not.toMatch(/Created|Updated|Duration/);
  });

  it("sorts by when a shift was last active, the newest first", async () => {
    const listed: ShiftsResponse = {
      projectId: "p1",
      shifts: [
        { ...SHIFT, id: "z-older", title: "older", lastActiveAt: "2026-12-10T06:00:00Z" },
        { ...SHIFT, id: "m-never", title: "never" },
        { ...SHIFT, id: "a-newer", title: "newer", lastActiveAt: "2026-12-19T06:00:00Z" },
      ],
    };
    stubFetch(() => Response.json(listed));
    renderWithProviders(
      <MemoryRouter>
        <ShiftsPanel projectId="p1" />
      </MemoryRouter>,
    );
    await screen.findAllByTestId("shift-card");
    await userEvent.click(await screen.findByRole("button", { name: "Sort" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Updated" }));
    await waitFor(() => { expect(screen.getAllByTestId("shift-card").map((card) => card.getAttribute("data-shift"))).toEqual(["a-newer", "z-older", "m-never"]); });
  });

  it("points to the Archive when every shift is filed", async () => {
    const listed: ShiftsResponse = { projectId: "p1", shifts: [{ ...SHIFT, place: SHIFT_PLACES.filed, archive: "tidy-logs", filedOn: "2026-12-13" }] };
    stubFetch(() => Response.json(listed));
    renderWithProviders(
      <MemoryRouter>
        <ShiftsPanel projectId="p1" />
      </MemoryRouter>,
    );
    expect(await screen.findByRole("link", { name: "Open the Archive" })).toHaveAttribute("href", "/projects/p1?tab=archive");
  });

  it("says an ended shift is not archived yet, and that a shift with no token record recorded none", async () => {
    const listed: ShiftsResponse = { projectId: "p1", shifts: [{ ...SHIFT, tokens: { input: 0, cacheWrite: 0, cacheRead: 0, output: 0, reasoning: 0 } }] };
    stubFetch(() => new Response(JSON.stringify(listed), { status: 200 }));
    renderWithProviders(
      <MemoryRouter>
        <ShiftsPanel projectId="p1" />
      </MemoryRouter>,
    );
    const card = within(await screen.findByTestId("shift-card"));
    expect(card.getByText("Not archived yet")).toBeInTheDocument();
    expect(card.getByTestId("shift-times")).toHaveTextContent("Agents worked30 minTokensNot recorded");
  });
});
