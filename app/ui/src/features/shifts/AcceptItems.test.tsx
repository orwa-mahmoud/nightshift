import { APPROVAL_POLICIES, RECEIPT_STATUSES } from "@contracts/catalog";
import { CHECK_TIMES, type ShiftChecks } from "@contracts/plans";
import { FINDING_KINDS, ITEM_STATES, REVIEW_STANDINGS, type ReviewStanding, type ShiftDetail, type ShiftItem } from "@contracts/shifts";
import { ActionCatalog } from "@shared/catalog/catalog";
import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useEffect, useState } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { emptyShift } from "../../../test/shift";
import { AcceptItems, waitingItems } from "./AcceptItems";

const item = (number: number, title: string): ShiftItem => ({ number, id: `i${String(number)}`, title, state: ITEM_STATES.ticked, closing: null, ownerMarked: false, receiptId: `r${String(number)}`, criteria: [], builder: null });
const review = (number: number, standing: ReviewStanding) => ({ itemId: `i${String(number)}`, receiptId: `r${String(number)}`, standing, open: 0, comments: [], verdicts: [] });

const SHIFT = emptyShift("night", {
  items: [item(1, "Paint"), item(2, "Wire"), item(3, "Sweep"), { ...item(4, "Roof"), state: ITEM_STATES.open }],
  reviews: [review(1, REVIEW_STANDINGS.waiting), review(2, REVIEW_STANDINGS.waiting), review(3, REVIEW_STANDINGS.reviewed), review(4, REVIEW_STANDINGS.waiting)],
  review: { findings: [{ kind: FINDING_KINDS.unverified, itemId: "i2", receiptId: "r2", decisionId: null, title: "Wire", note: "the fuse box" }], first: [], recordedOrder: false },
});

const waitingLabels = (shift: ShiftDetail) => waitingItems(shift).map(({ label, doubt }) => [label, doubt?.kind ?? null]);

describe("accepting finished items together", () => {
  afterEach(() => vi.unstubAllGlobals());

  it("doubts no item for being unchecked when the shift was asked for no checks", () => {
    const checking = (kind: ShiftChecks["kind"]) => ({ checks: { kind, count: null }, lastRanAt: null, itemsSince: 2, due: false });
    expect(waitingLabels({ ...SHIFT, checking: checking(CHECK_TIMES.item) })).toEqual([["2. Wire", FINDING_KINDS.unverified], ["1. Paint", null]]);
    expect(waitingLabels({ ...SHIFT, checking: checking(CHECK_TIMES.never) })).toEqual([["1. Paint", null], ["2. Wire", null]]);
  });

  it("names what was not verified first, and accepts only the items left chosen", async () => {
    const sent: { url: string; body: unknown }[] = [];
    stubFetch(({ url, body }) => {
      sent.push({ url, body });
      return Response.json({ review: null });
    });
    renderWithProviders(<AcceptItems projectId="p1" shift={SHIFT} />);
    await userEvent.click(await screen.findByRole("button", { name: "Accept all" }));
    const dialog = await screen.findByRole("dialog");
    const boxes = within(dialog).getAllByRole("checkbox", { name: /^\d+\./ });
    expect(boxes).toHaveLength(2);
    expect(boxes[0]).toBe(within(dialog).getByRole("checkbox", { name: "2. Wire" }));
    await userEvent.click(within(dialog).getByRole("checkbox", { name: "Choose all 2" }));
    expect(within(dialog).getByRole("button", { name: "Accept (0)" })).toBeDisabled();
    await userEvent.click(within(dialog).getByRole("checkbox", { name: "Choose all 2" }));
    expect(dialog).toHaveTextContent("the fuse box");
    await userEvent.click(within(dialog).getByRole("checkbox", { name: "2. Wire" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Accept (1)" }));
    await waitFor(() => { expect(sent).toEqual([{ url: "/api/projects/p1/shifts/night/receipts/r1/review", body: { action: "accept" } }]); });
    await waitFor(() => { expect(screen.queryByRole("dialog")).toBeNull(); });
  });

  it("leaves an item that finishes while the list is open for the person to tick", async () => {
    const Running = () => {
      const [shift, setShift] = useState(SHIFT);
      useEffect(() => {
        const finish = () => { setShift({ ...SHIFT, items: SHIFT.items.map((each) => ({ ...each, state: ITEM_STATES.ticked })) }); };
        window.addEventListener("item-finished", finish);
        return () => { window.removeEventListener("item-finished", finish); };
      }, []);
      return <AcceptItems projectId="p1" shift={shift} />;
    };
    renderWithProviders(<Running />);
    await userEvent.click(await screen.findByRole("button", { name: "Accept all" }));
    const dialog = within(await screen.findByRole("dialog"));
    act(() => { window.dispatchEvent(new Event("item-finished")); });
    expect(dialog.getByRole("checkbox", { name: "4. Roof" })).not.toBeChecked();
    expect(dialog.getByRole("checkbox", { name: "1. Paint" })).toBeChecked();
    expect(dialog.getByRole("button", { name: "Accept (2)" })).toBeEnabled();
  });

  it("accepts nothing for an agent, even where agents work without asking", async () => {
    const fetch = stubFetch(() => Response.json({ review: null }));
    const catalog = new ActionCatalog(APPROVAL_POLICIES.never);
    renderWithProviders(<AcceptItems projectId="p1" shift={SHIFT} />, { catalog });
    await screen.findByRole("button", { name: "Accept all" });
    const receipt = await catalog.execute({ key: "shift.accept-items", args: { receiptIds: ["r1"] }, idempotencyKey: "agent-1" });
    expect(receipt.status).toBe(RECEIPT_STATUSES.rejected);
    expect(fetch).not.toHaveBeenCalled();
  });
});
