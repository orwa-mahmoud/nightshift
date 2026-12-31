import { CHECK_TIMES, type ShiftChecks } from "@contracts/plans";
import { FINDING_KINDS, type ShiftFinding } from "@contracts/shifts";
import { screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { renderWithProviders } from "../../../test/render";
import { emptyShift } from "../../../test/shift";
import { ShiftReviewCard } from "./shift-review";

const unverified = (note: string | null): ShiftFinding => ({ kind: FINDING_KINDS.unverified, itemId: "i1", receiptId: note === null ? null : "r1", decisionId: null, title: "Paint", note });

/** The groups that hold an item, for one item nothing checked in a shift asked to run its checks at `kind`. */
const groupsOf = async (kind: ShiftChecks["kind"], note: string | null) => {
  const shift = emptyShift("night", {
    checking: { checks: { kind, count: null }, lastRanAt: null, itemsSince: 1, due: false },
    review: { findings: [unverified(note)], first: [], recordedOrder: false },
  });
  renderWithProviders(<ShiftReviewCard projectId="p1" shift={shift} onOpenReceipt={vi.fn()} onList={vi.fn()} />);
  const tiles = await screen.findAllByTestId("review-group");
  return tiles.filter((tile) => tile.getAttribute("data-empty") === "false").map((tile) => tile.getAttribute("data-kind"));
};

describe("a shift's summary", () => {
  it("names a check that was asked for and did not run", async () => {
    expect(await groupsOf(CHECK_TIMES.item, "npm test")).toEqual([FINDING_KINDS.unverified]);
  });

  it("says nothing of a check that did not run when the shift was asked for no checks", async () => {
    expect(await groupsOf(CHECK_TIMES.never, "npm test")).toEqual([]);
  });
});
