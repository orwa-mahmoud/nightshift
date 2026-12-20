import type { ItemCompetition, ShiftDetail } from "@contracts/shifts";
import { COMPETITION_PACES, ITEM_STATES, CANDIDATE_STATES, SHIFT_PLACES, VERDICT_STANDINGS } from "@contracts/shifts";
import { cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { emptyShift } from "../../../test/shift";
import { AttemptLanes } from "./AttemptLanes";

const lane = (number: number, over: Partial<ItemCompetition["candidates"][number]> = {}): ItemCompetition["candidates"][number] => ({
  number,
  seat: "codex",
  state: CANDIDATE_STATES.ended,
  agent: `night-attempt${String(number)}-aa11`,
  branch: `shift/night-attempt${String(number)}-aa11`,
  commits: "2",
  account: null,
  ...over,
});

const ATTEMPTS: ItemCompetition = {
  itemId: "aa11",
  count: 3,
  pace: COMPETITION_PACES.sequential,
  paceWords: "one after the other",
  judge: { person: true, coordinator: false, models: ["claude model opus"] },
  strategy: null,
  judging: null,
  candidates: [lane(1, { seat: "claude model opus", account: ".nightshift/shifts/night/receipts/01-x-aa11/attempts/attempt-1.md" }), lane(2), lane(3, { seat: "", state: CANDIDATE_STATES.waiting, agent: null, branch: "", commits: "" })],
  judges: [{ number: 1, seat: "claude model opus", state: CANDIDATE_STATES.ended, agent: "night-judge1-aa11", branch: "", commits: "", account: null }],
  verdicts: [{ take: 1, with: [], by: "judge 1", standing: VERDICT_STANDINGS.recommended, at: "2026-12-13 10:00", why: "It passes the bench." }],
};

const shiftWith = (attempts: readonly ItemCompetition[], over: Partial<ShiftDetail> = {}): ShiftDetail =>
  emptyShift("night", {
    place: SHIFT_PLACES.live,
    items: [{ number: 1, id: "aa11", title: "Speed up the export.", state: ITEM_STATES.open, receiptId: null, criteria: [], builder: null }],
    competitions: attempts,
    ...over,
  });

describe("an item's several attempts on its shift's page", () => {
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  it("shows nothing for a shift whose items are each worked once", () => {
    renderWithProviders(<AttemptLanes projectId="p1" shift={shiftWith([])} />);
    expect(screen.queryByTestId("attempt-lanes")).toBeNull();
  });

  it("shows each lane, the judges and the recommendation, and says the item waits for the person", async () => {
    renderWithProviders(<AttemptLanes projectId="p1" shift={shiftWith([ATTEMPTS])} />);
    const item = within(await screen.findByTestId("item-attempts"));
    expect(item.getByText("1. Speed up the export.")).toBeInTheDocument();
    expect(item.getByText("3 attempts, one after the other, judged by you, after claude model opus")).toBeInTheDocument();
    expect(item.getAllByTestId("attempt-lane").map((row) => [row.getAttribute("data-lane"), row.getAttribute("data-state")])).toEqual([["1", "ended"], ["2", "ended"], ["3", "waiting"]]);
    expect(item.getByText("the item's own worker")).toBeInTheDocument();
    expect(item.getByRole("link", { name: "Read its account" })).toHaveAttribute("href", expect.stringContaining("attempts/attempt-1.md"));
    expect(item.getByTestId("attempt-judge")).toHaveTextContent("Judge 1 · claude model opus · Ended");
    expect(item.getByTestId("attempt-verdict")).toHaveTextContent("Attempt 1 is recommendedBy judge 1 · 2026-12-13 10:00It passes the bench.");
    expect(item.getByTestId("attempt-waits")).toHaveTextContent("This item waits for your choice.");
  });

  it("records the person's choice of one attempt with parts of another", async () => {
    const sent: unknown[] = [];
    stubFetch(({ url, method, body }) => {
      if (method === "POST" && url === "/api/projects/p1/shifts/night/items/aa11/competition") {
        sent.push(body);
        return Response.json({ competition: null });
      }
      return new Response(null, { status: 404 });
    });
    renderWithProviders(<AttemptLanes projectId="p1" shift={shiftWith([ATTEMPTS])} />);
    fireEvent.click(await screen.findByRole("button", { name: "Choose an attempt" }));
    const form = within(screen.getByTestId("attempt-choice"));
    const confirm = form.getByRole("button", { name: "Record my choice" });
    expect(confirm).toBeDisabled();
    fireEvent.click(form.getByRole("combobox", { name: "Take" }));
    // Only the attempts that were made can be taken.
    expect(screen.queryByRole("option", { name: "Attempt 3" })).toBeNull();
    fireEvent.click(await screen.findByRole("option", { name: "Attempt 2" }));
    // The label names both the field and its list of choices; the field is the one to open.
    const combine = form.getAllByLabelText("Combine parts of").find((element) => element.tagName === "INPUT");
    if (combine === undefined) throw new Error("the field to combine attempts is not on the form");
    fireEvent.click(combine);
    fireEvent.click(await screen.findByRole("option", { name: "Attempt 1" }));
    fireEvent.change(form.getByRole("textbox", { name: "Why" }), { target: { value: "Two is simpler; keep the tests from one." } });
    fireEvent.click(confirm);
    await waitFor(() => { expect(sent).toEqual([{ take: 2, with: [1], why: "Two is simpler; keep the tests from one." }]); });
    expect(await screen.findByText("Your choice is recorded. The shift is told and merges it.")).toBeInTheDocument();
  });

  it("shows the choice that stands first, marks its lane, and offers no choice on a filed shift", async () => {
    const chosen: ItemCompetition = { ...ATTEMPTS, verdicts: [...ATTEMPTS.verdicts, { take: 2, with: [1], by: "the person", standing: VERDICT_STANDINGS.chosen, at: "2026-12-13 10:20", why: "Simpler." }] };
    renderWithProviders(<AttemptLanes projectId="p1" shift={shiftWith([chosen], { place: SHIFT_PLACES.filed, archive: "2026-12-13-night" })} />);
    const verdicts = await screen.findAllByTestId("attempt-verdict");
    expect(verdicts.map((verdict) => verdict.getAttribute("data-standing"))).toEqual([VERDICT_STANDINGS.chosen, VERDICT_STANDINGS.recommended]);
    expect(verdicts[0]).toHaveTextContent("Attempt 2 was taken, with parts of 1");
    expect(screen.getAllByTestId("attempt-lane").find((row) => row.getAttribute("data-taken") === "true")).toHaveAttribute("data-lane", "2");
    expect(screen.queryByTestId("attempt-waits")).toBeNull();
    expect(screen.queryByRole("button", { name: "Choose an attempt" })).toBeNull();
  });
});
