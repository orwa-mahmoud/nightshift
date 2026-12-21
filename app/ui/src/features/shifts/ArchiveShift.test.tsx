import { HTTP_STATUS } from "@contracts/api";
import { AGENT_ROLES, PAUSE_REASONS, SHIFT_ERROR_CODES, SHIFT_PLACES, SHIFT_STATES, type ShiftDetail, type ShiftsResponse } from "@contracts/shifts";
import { screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router";
import { afterEach, describe, expect, it, vi } from "vitest";
import { stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { emptyShift } from "../../../test/shift";
import { ArchiveShift } from "./ArchiveShift";
import { ShiftsPanel } from "./ShiftsPanel";

const paused = emptyShift("night", { state: SHIFT_STATES.stopped, open: 1, stopped: 2, pause: { from: "2026-12-19T21:40:00Z", to: null, why: PAUSE_REASONS.owner, said: null }, leaves: { items: 3, decisions: 0, findings: 2 } });
const finished = emptyShift("day", { state: SHIFT_STATES.ended, ticked: 2, leaves: { items: 0, decisions: 0, findings: 0 } });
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

  it("archives a paused shift only after naming what it really leaves open, and shows a refusal", async () => {
    const sent = archiving(() => refused("the Reviewer still works"));
    renderWithProviders(<MemoryRouter><ArchiveShift projectId="p1" shift={paused} /></MemoryRouter>);
    await userEvent.click(await screen.findByRole("button", { name: "Archive" }));
    const dialog = await screen.findByRole("dialog");
    expect(dialog).toHaveTextContent("Unfinished items (3) become drafts");
    expect(dialog).toHaveTextContent("Open findings (2) go to the project's findings.");
    expect(dialog).not.toHaveTextContent("Open decisions");
    expect(dialog).toHaveTextContent("An archived shift cannot be resumed.");
    expect(sent).toEqual([]);
    await userEvent.click(within(dialog).getByRole("button", { name: "Archive" }));
    await vi.waitFor(() => { expect(sent).toEqual(["/api/projects/p1/shifts/night/file"]); });
    expect(await screen.findByRole("alert")).toHaveTextContent("the Reviewer still works");
  });

  it("archives a finished shift, saying in one line that nothing is left open", async () => {
    const sent = archiving(() => Response.json({ outcome: "filed", shiftId: "day~day" }));
    renderWithProviders(<MemoryRouter><ArchiveShift projectId="p1" shift={finished} /></MemoryRouter>);
    expect(await screen.findByTestId("archive-section")).toHaveTextContent("This shift is finished.");
    await userEvent.click(screen.getByRole("button", { name: "Archive" }));
    const leaves = await screen.findByTestId("archive-leaves");
    expect(leaves).toHaveTextContent(/^Nothing is left open\. It moves to the Archive whole\.$/);
    await userEvent.click(within(await screen.findByRole("dialog")).getByRole("button", { name: "Archive" }));
    await vi.waitFor(() => { expect(sent).toEqual(["/api/projects/p1/shifts/day/file"]); });
  });

  it("says it cannot tell what is left open when the records could not be read", async () => {
    archiving(() => refused("unused"));
    renderWithProviders(<MemoryRouter><ArchiveShift projectId="p1" shift={{ ...finished, leaves: null }} /></MemoryRouter>);
    await userEvent.click(await screen.findByRole("button", { name: "Archive" }));
    expect(await screen.findByTestId("archive-leaves")).toHaveTextContent("What is left open could not be read.");
  });

  it("shows a shift at work the button disabled, with the reason", async () => {
    renderWithProviders(<MemoryRouter><ArchiveShift projectId="p1" shift={running} /></MemoryRouter>);
    expect(await screen.findByTestId("archive-section")).toHaveTextContent("It is at work. Stop it first to archive it.");
    expect(screen.getByRole("button", { name: "Archive" })).toHaveAttribute("aria-disabled", "true");
  });

  it.each<[string, Partial<ShiftDetail>]>([
    ["an archived shift", { place: SHIFT_PLACES.filed, archive: "day" }],
    ["one of its agents", { role: AGENT_ROLES.reviewer, parentId: "night" }],
    ["a shift that never started", { state: SHIFT_STATES.notArmed, open: 2 }],
  ])("offers no Archive on %s", (_, over) => {
    renderWithProviders(<MemoryRouter><ArchiveShift projectId="p1" shift={{ ...finished, ...over }} /></MemoryRouter>);
    expect(screen.queryByRole("button", { name: "Archive" })).toBeNull();
  });
});

describe("archiving shifts from the Shifts tab", () => {
  afterEach(() => vi.unstubAllGlobals());

  const finishedToo = emptyShift("dusk", { state: SHIFT_STATES.ended, ticked: 1, leaves: { items: 0, decisions: 1, findings: 0 } });
  const listed: ShiftsResponse = { projectId: "p1", shifts: [running, paused, finished, finishedToo] };
  const answered = (url: string) => Response.json({ outcome: "filed", shiftId: url.split("/").at(-2) ?? "" });

  it("archives every finished shift at once, adding up what they leave open", async () => {
    const sent = archiving(answered, listed);
    renderWithProviders(<MemoryRouter><ShiftsPanel projectId="p1" /></MemoryRouter>);
    await userEvent.click(await screen.findByRole("button", { name: "Archive all finished" }));
    const dialog = await screen.findByRole("dialog");
    expect(dialog).toHaveTextContent("Archive the chosen shifts (2)?");
    expect(dialog).toHaveTextContent("Open decisions (1) go to the project's decisions.");
    expect(dialog).not.toHaveTextContent("Unfinished items");
    expect(dialog).not.toHaveTextContent("cannot be resumed");
    await userEvent.click(within(dialog).getByRole("button", { name: "Archive" }));
    await vi.waitFor(() => { expect(sent.toSorted()).toEqual(["/api/projects/p1/shifts/day/file", "/api/projects/p1/shifts/dusk/file"]); });
  });

  it("archives the shifts chosen on their cards, and one from its own card; the one at work stays disabled", async () => {
    const sent = archiving(answered, listed);
    renderWithProviders(<MemoryRouter><ShiftsPanel projectId="p1" /></MemoryRouter>);
    const card = async (id: string) => within((await screen.findAllByTestId("shift-card")).find((one) => one.getAttribute("data-shift") === id) ?? document.body);
    expect((await card("dawn")).getByRole("button", { name: "Archive" })).toHaveAttribute("aria-disabled", "true");
    expect((await card("dawn")).queryByRole("checkbox")).toBeNull();
    await userEvent.click((await card("night")).getByRole("checkbox", { name: "Choose night" }));
    await userEvent.click((await card("dusk")).getByRole("checkbox", { name: "Choose dusk" }));
    expect(screen.getByTestId("archive-bar")).toHaveTextContent("2 chosen");
    await userEvent.click(screen.getByRole("button", { name: "Archive chosen" }));
    await userEvent.click(within(await screen.findByRole("dialog")).getByRole("button", { name: "Archive" }));
    await vi.waitFor(() => { expect(sent.toSorted()).toEqual(["/api/projects/p1/shifts/dusk/file", "/api/projects/p1/shifts/night/file"]); });
    await userEvent.click((await card("day")).getByRole("button", { name: "Archive" }));
    expect(await screen.findByRole("dialog")).toHaveTextContent("Archive day?");
  });

  it("stops at the first refusal and shows it", async () => {
    const sent = archiving(() => refused("the Reviewer still works"), listed);
    renderWithProviders(<MemoryRouter><ShiftsPanel projectId="p1" /></MemoryRouter>);
    await userEvent.click(await screen.findByRole("button", { name: "Archive all finished" }));
    await userEvent.click(within(await screen.findByRole("dialog")).getByRole("button", { name: "Archive" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("the Reviewer still works");
    // The second finished shift is not tried once the first was refused.
    expect(sent).toHaveLength(1);
  });
});
