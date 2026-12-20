import { HTTP_STATUS } from "@contracts/api";
import { PAUSE_REASONS, SHIFT_ERROR_CODES, SHIFT_PLACES, SHIFT_STATES, type ShiftDetail } from "@contracts/shifts";
import { screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router";
import { afterEach, describe, expect, it, vi } from "vitest";
import { overviewOf } from "../../../test/agents";
import { stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { emptyShift } from "../../../test/shift";
import { FileShift } from "./FileShift";
import { PausedShift } from "./PausedShift";
import { PauseHistory } from "./PauseHistory";

const paused = emptyShift("night", { state: SHIFT_STATES.stopped, open: 1, pause: { from: "2026-12-19T21:40:00Z", to: null, why: PAUSE_REASONS.owner, said: "back after breakfast" } });

describe("a paused shift", () => {
  afterEach(() => vi.unstubAllGlobals());

  const open = (answer: (trusted: boolean) => Response) => {
    const sent: unknown[] = [];
    stubFetch(({ url, method, body }) => {
      if (method === "POST" && url === "/api/projects/p1/shifts/night/resume") {
        sent.push(body);
        return answer((body as { trustFolder?: boolean }).trustFolder === true);
      }
      return url === "/api/agents" ? Response.json(overviewOf([])) : new Response(null, { status: HTTP_STATUS.notFound });
    });
    return sent;
  };

  it("says why it is paused in the owner's words, and Resume goes on with that shift", async () => {
    const sent = open(() => Response.json({ outcome: "started", shiftId: "night" }));
    renderWithProviders(<PausedShift projectId="p1" shift={paused} />);
    const card = await screen.findByTestId("paused-shift");
    expect(card).toHaveTextContent("You stopped it.");
    expect(card).toHaveTextContent("back after breakfast");
    await userEvent.click(screen.getByRole("button", { name: "Resume" }));
    await vi.waitFor(() => { expect(sent).toEqual([{}]); });
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("asks for trust when the agent does, and resumes once the person gives it; another refusal is shown", async () => {
    const refused = (error: string, message?: string) => Response.json({ error, ...(message === undefined ? {} : { message }) }, { status: HTTP_STATUS.conflict });
    const sent = open((trusted) => (trusted ? refused(SHIFT_ERROR_CODES.actionFailed) : refused(SHIFT_ERROR_CODES.folderUntrusted)));
    renderWithProviders(<PausedShift projectId="p1" shift={paused} />);
    await userEvent.click(await screen.findByRole("button", { name: "Resume" }));
    await userEvent.click(await screen.findByRole("button", { name: "Trust the folder and resume" }));
    await vi.waitFor(() => { expect(sent).toEqual([{}, { trustFolder: true }]); });
    expect(await screen.findByRole("alert")).toBeInTheDocument();
  });

  it("starts a shift whose agent never came up", async () => {
    const sent = open(() => Response.json({ shiftId: "day" }));
    renderWithProviders(<PausedShift projectId="p1" shift={{ ...paused, state: SHIFT_STATES.notArmed, pause: null, open: 2 }} />);
    await userEvent.click(await screen.findByRole("button", { name: "Start the shift" }));
    await vi.waitFor(() => { expect(sent).toEqual([{}]); });
  });

  it.each<[string, Partial<ShiftDetail>]>([
    ["a running shift", { state: SHIFT_STATES.armed, pause: null }],
    ["a filed shift that kept open work", { place: SHIFT_PLACES.filed, archive: "night", pause: null }],
    ["one agent that was stopped", { role: "reviewer", parentId: "day", pause: null }],
  ])("offers no Resume on %s", (_, over) => {
    open(() => new Response(null, { status: HTTP_STATUS.notFound }));
    renderWithProviders(<PausedShift projectId="p1" shift={{ ...paused, ...over }} />);
    expect(screen.queryByRole("button", { name: "Resume" })).toBeNull();
  });

  it("files the shift only after saying where its open work goes, and shows what stayed where it was", async () => {
    const sent: string[] = [];
    stubFetch(({ url, method }) => {
      if (method !== "POST") return new Response(null, { status: HTTP_STATUS.notFound });
      sent.push(url);
      return Response.json({ error: SHIFT_ERROR_CODES.actionFailed, detail: "the Reviewer still works" }, { status: HTTP_STATUS.conflict });
    });
    renderWithProviders(<MemoryRouter><FileShift projectId="p1" shift={{ ...paused, stopped: 2 }} /></MemoryRouter>);
    await userEvent.click(await screen.findByRole("button", { name: "File this shift" }));
    const dialog = await screen.findByRole("dialog");
    expect(dialog).toHaveTextContent("Unfinished items (3) become drafts");
    expect(sent).toEqual([]);
    await userEvent.click(within(dialog).getByRole("button", { name: "File this shift" }));
    await vi.waitFor(() => { expect(sent).toEqual(["/api/projects/p1/shifts/night/file"]); });
    expect(await screen.findByRole("alert")).toHaveTextContent("the Reviewer still works");
  });

  it("lists every pause with its reason and length, the one that stands last", () => {
    renderWithProviders(
      <PauseHistory
        history={{
          startedAt: "2026-12-19T20:00:00Z",
          finishedAt: null,
          elapsedSeconds: 7200,
          pausedSeconds: 1800,
          pauses: [
            { from: "2026-12-19T20:30:00Z", to: "2026-12-19T21:00:00Z", why: PAUSE_REASONS.deadline, said: null },
            { from: "2026-12-19T22:00:00Z", to: null, why: PAUSE_REASONS.owner, said: "enough" },
          ],
        }}
      />,
    );
    const [first, second] = screen.getAllByTestId("pause");
    expect(first).toHaveTextContent(/30 min.*Its deadline passed\./);
    expect(second).toHaveTextContent(/since .*You stopped it\. “enough”/);
  });
});
