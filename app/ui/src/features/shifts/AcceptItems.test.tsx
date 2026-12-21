import { FINDING_KINDS, ITEM_STATES, REVIEW_STANDINGS, type ReviewStanding, type ShiftItem } from "@contracts/shifts";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { emptyShift } from "../../../test/shift";
import { AcceptItems } from "./AcceptItems";

const item = (number: number, title: string): ShiftItem => ({ number, id: `i${String(number)}`, title, state: ITEM_STATES.ticked, receiptId: `r${String(number)}`, criteria: [], builder: null });
const review = (number: number, standing: ReviewStanding) => ({ itemId: `i${String(number)}`, receiptId: `r${String(number)}`, standing, open: 0, comments: [], verdicts: [] });

const SHIFT = emptyShift("night", {
  items: [item(1, "Paint"), item(2, "Wire"), item(3, "Sweep"), { ...item(4, "Roof"), state: ITEM_STATES.open }],
  reviews: [review(1, REVIEW_STANDINGS.waiting), review(2, REVIEW_STANDINGS.waiting), review(3, REVIEW_STANDINGS.reviewed), review(4, REVIEW_STANDINGS.waiting)],
  review: { findings: [{ kind: FINDING_KINDS.unverified, itemId: "i2", receiptId: "r2", decisionId: null, title: "Wire", note: "the fuse box" }], first: [], recordedOrder: false },
});

describe("accepting finished items together", () => {
  afterEach(() => vi.unstubAllGlobals());

  it("names what was not verified first, and accepts only the items left chosen", async () => {
    const sent: { url: string; body: unknown }[] = [];
    stubFetch(({ url, body }) => {
      sent.push({ url, body });
      return Response.json({ review: null });
    });
    renderWithProviders(<AcceptItems projectId="p1" shift={SHIFT} />);
    await userEvent.click(await screen.findByRole("button", { name: "Accept all" }));
    const dialog = await screen.findByRole("dialog");
    const boxes = within(dialog).getAllByRole("checkbox");
    expect(boxes).toHaveLength(2);
    expect(boxes[0]).toBe(within(dialog).getByRole("checkbox", { name: "2. Wire" }));
    expect(dialog).toHaveTextContent("the fuse box");
    await userEvent.click(within(dialog).getByRole("checkbox", { name: "2. Wire" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Accept (1)" }));
    await waitFor(() => { expect(sent).toEqual([{ url: "/api/projects/p1/shifts/night/receipts/r1/review", body: { action: "accept" } }]); });
  });
});
