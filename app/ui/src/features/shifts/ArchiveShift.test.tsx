import { HTTP_STATUS } from "@contracts/api";
import { AGENT_ROLES, ITEM_BECOMES, PAUSE_REASONS, SHIFT_ERROR_CODES, SHIFT_PLACES, SHIFT_STATES, type ShiftDetail, type ShiftsResponse } from "@contracts/shifts";
import { act, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { createMemoryRouter, MemoryRouter, RouterProvider } from "react-router";
import { afterEach, describe, expect, it, vi } from "vitest";
import { holdRequests, stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { emptyShift } from "../../../test/shift";
import { ArchiveShift } from "./ArchiveShift";
import { NOBODY } from "./at-work";
import { ShiftsPanel } from "./ShiftsPanel";

const paused = emptyShift("night", { state: SHIFT_STATES.stopped, open: 1, stopped: 2, pause: { from: "2026-12-19T21:40:00Z", to: null, why: PAUSE_REASONS.owner, said: null }, leaves: { items: [{ id: "aa11", title: "Wire the lamp." }, { id: "bb22", title: "Dim the lamp." }], decisions: [], findings: 2 } });
const finished = emptyShift("day", { state: SHIFT_STATES.ended, ticked: 2, leaves: { items: [], decisions: [], findings: 0 } });
const running = emptyShift("dawn", { state: SHIFT_STATES.armed, open: 1 });

/** Answers every archiving with `answer`, and keeps the addresses it was asked at. */
const archiving = (answer: (url: string) => Response, listed?: ShiftsResponse) => {
  const sent: string[] = [];
  stubFetch(({ url, method }) => {
    if (method === "POST") {
      sent.push(url);
      return answer(url);
    }
    return listed === undefined ? new Response(null, { status: HTTP_STATUS.notFound }) : Response.json(listed);
  });
  return sent;
};

const refused = (detail: string) => Response.json({ error: SHIFT_ERROR_CODES.actionFailed, detail }, { status: HTTP_STATUS.conflict });

describe("archiving a shift from its page", () => {
  afterEach(() => vi.unstubAllGlobals());

  it("archives a paused shift only once each item it names has a choice, sends the choices, and shows a refusal", async () => {
    const bodies: unknown[] = [];
    stubFetch(({ url, method, body }) => {
      if (method !== "POST") return new Response(null, { status: HTTP_STATUS.notFound });
      bodies.push([url, body]);
      return refused("the Reviewer still works");
    });
    renderWithProviders(<MemoryRouter><ArchiveShift projectId="p1" shift={paused} work={NOBODY} /></MemoryRouter>);
    await userEvent.click(await screen.findByRole("button", { name: "Archive" }));
    const dialog = await screen.findByRole("dialog");
    expect(dialog).toHaveTextContent("Open findings (2) go to the project's findings.");
    expect(dialog).not.toHaveTextContent("Open decisions");
    expect(dialog).toHaveTextContent("An archived shift cannot be resumed.");
    const archive = within(dialog).getByRole("button", { name: "Archive" });
    const choose = async (item: string, choice: string) => { await userEvent.click(within(within(dialog).getByRole("radiogroup", { name: item })).getByRole("radio", { name: choice })); };
    expect(archive).toBeDisabled();
    await choose("Wire the lamp.", "Not needed");
    expect(archive).toBeDisabled();
    await choose("Dim the lamp.", "Move to Drafts");
    expect(archive).toBeEnabled();
    expect(bodies).toEqual([]);
    await userEvent.click(archive);
    const items = [{ id: "aa11", becomes: ITEM_BECOMES.notNeeded }, { id: "bb22", becomes: ITEM_BECOMES.drafts }];
    await vi.waitFor(() => { expect(bodies).toEqual([["/api/projects/p1/shifts/night/file", { items, keepDecisions: [] }]]); });
    expect(await screen.findByRole("alert")).toHaveTextContent("the Reviewer still works");
  });

  it("archives a finished shift, saying in one line that nothing is left open", async () => {
    const sent = archiving(() => Response.json({ outcome: "filed", shiftId: "day~day" }));
    renderWithProviders(<MemoryRouter><ArchiveShift projectId="p1" shift={finished} work={NOBODY} /></MemoryRouter>);
    expect(await screen.findByTestId("archive-section")).toHaveTextContent("This shift is finished.");
    await userEvent.click(screen.getByRole("button", { name: "Archive" }));
    const leaves = await screen.findByTestId("archive-leaves");
    expect(leaves).toHaveTextContent(/^Nothing is left open\. It moves to the Archive whole\.$/);
    await userEvent.click(within(await screen.findByRole("dialog")).getByRole("button", { name: "Archive" }));
    await vi.waitFor(() => { expect(sent).toEqual(["/api/projects/p1/shifts/day/file"]); });
  });

  it("leaves a person who went to another page meanwhile where they are", async () => {
    archiving(() => Response.json({ outcome: "filed", shiftId: "day~day" }));
    const router = createMemoryRouter([{ path: "/", element: <ArchiveShift projectId="p1" shift={finished} work={NOBODY} /> }, { path: "*", element: <p>Another page</p> }]);
    renderWithProviders(<RouterProvider router={router} />);
    await userEvent.click(await screen.findByRole("button", { name: "Archive" }));
    const answer = holdRequests("POST");
    await userEvent.click(within(await screen.findByRole("dialog")).getByRole("button", { name: "Archive" }));
    await act(() => router.navigate("/elsewhere"));
    await act(async () => {
      answer();
      await new Promise((resolve) => { setTimeout(resolve, 50); });
    });
    expect(router.state.location.pathname).toBe("/elsewhere");
  });

  it("says it cannot tell what is left open when the records could not be read", async () => {
    archiving(() => refused("unused"));
    renderWithProviders(<MemoryRouter><ArchiveShift projectId="p1" shift={{ ...finished, leaves: null }} work={NOBODY} /></MemoryRouter>);
    await userEvent.click(await screen.findByRole("button", { name: "Archive" }));
    expect(await screen.findByTestId("archive-leaves")).toHaveTextContent("What is left open could not be read.");
  });

  it.each<[string, Partial<ShiftDetail>]>([
    ["a shift at work", { state: SHIFT_STATES.armed }],
    ["an archived shift", { place: SHIFT_PLACES.filed, archive: "day" }],
    ["one of its agents", { role: AGENT_ROLES.reviewer, parentId: "night" }],
    ["a shift that never started", { state: SHIFT_STATES.notArmed, open: 2 }],
  ])("offers no Archive on %s", (_, over) => {
    renderWithProviders(<MemoryRouter><ArchiveShift projectId="p1" shift={{ ...finished, ...over }} work={NOBODY} /></MemoryRouter>);
    expect(screen.queryByRole("button", { name: "Archive" })).toBeNull();
  });
});

describe("archiving shifts from the Shifts tab", () => {
  afterEach(() => vi.unstubAllGlobals());

  const finishedToo = emptyShift("dusk", { state: SHIFT_STATES.ended, ticked: 1, leaves: { items: [], decisions: [{ id: "ab12", title: "Which colour?" }], findings: 0 } });
  const listed: ShiftsResponse = { projectId: "p1", shifts: [running, paused, finished, finishedToo] };
  const answered = (url: string) => Response.json({ outcome: "filed", shiftId: url.split("/").at(-2) ?? "" });

  it("archives every finished shift at once, asking about the decision one of them leaves open", async () => {
    const sent = archiving(answered, listed);
    renderWithProviders(<MemoryRouter><ShiftsPanel projectId="p1" /></MemoryRouter>);
    await userEvent.click(await screen.findByRole("button", { name: "Archive all finished" }));
    const dialog = await screen.findByRole("dialog");
    expect(dialog).toHaveTextContent("Archive the chosen shifts (2)?");
    expect(dialog).not.toHaveTextContent("Unfinished items");
    expect(dialog).not.toHaveTextContent("cannot be resumed");
    expect(within(dialog).getByRole("button", { name: "Archive" })).toBeDisabled();
    await userEvent.click(within(within(dialog).getByRole("radiogroup", { name: "Which colour?" })).getByRole("radio", { name: "Keep open in the project" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Archive" }));
    await vi.waitFor(() => { expect(sent.toSorted()).toEqual(["/api/projects/p1/shifts/day/file", "/api/projects/p1/shifts/dusk/file"]); });
  });

  it("archives the shifts chosen on their cards, and one from its own card; the one at work offers neither", async () => {
    const sent = archiving(answered, listed);
    renderWithProviders(<MemoryRouter><ShiftsPanel projectId="p1" /></MemoryRouter>);
    const card = async (id: string) => within((await screen.findAllByTestId("shift-card")).find((one) => one.getAttribute("data-shift") === id) ?? document.body);
    expect((await card("dawn")).queryByRole("button", { name: "Archive" })).toBeNull();
    expect((await card("dawn")).queryByRole("checkbox")).toBeNull();
    await userEvent.click((await card("night")).getByRole("checkbox", { name: "Choose night" }));
    await userEvent.click((await card("dusk")).getByRole("checkbox", { name: "Choose dusk" }));
    expect(screen.getByTestId("archive-bar")).toHaveTextContent("2 chosen");
    await userEvent.click(screen.getByRole("button", { name: "Archive chosen" }));
    const dialog = await screen.findByRole("dialog");
    for (const item of within(dialog).getAllByRole("radio", { name: "Already done" })) await userEvent.click(item);
    await userEvent.click(within(dialog).getByRole("radio", { name: "Keep open in the project" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Archive" }));
    await vi.waitFor(() => { expect(sent.toSorted()).toEqual(["/api/projects/p1/shifts/dusk/file", "/api/projects/p1/shifts/night/file"]); });
    await userEvent.click((await card("day")).getByRole("button", { name: "Archive" }));
    expect(await screen.findByRole("dialog")).toHaveTextContent("Archive day?");
  });

  it("stops at the first refusal and shows it", async () => {
    const sent = archiving(() => refused("the Reviewer still works"), listed);
    renderWithProviders(<MemoryRouter><ShiftsPanel projectId="p1" /></MemoryRouter>);
    await userEvent.click(await screen.findByRole("button", { name: "Archive all finished" }));
    const dialog = await screen.findByRole("dialog");
    await userEvent.click(within(dialog).getByRole("radio", { name: "Keep open in the project" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Archive" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("the Reviewer still works");
    // The second finished shift is not tried once the first was refused.
    expect(sent).toHaveLength(1);
  });
});
