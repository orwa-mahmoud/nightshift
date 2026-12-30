import { HTTP_STATUS } from "@contracts/api";
import { ITEM_CLOSINGS, ITEM_STATES, PAUSE_REASONS, SHIFT_ERROR_CODES, SHIFT_STATES, type ShiftDeletePreview, type ShiftDetail, type ShiftItem } from "@contracts/shifts";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router";
import { afterEach, describe, expect, it, vi } from "vitest";
import { stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { emptyShift } from "../../../test/shift";
import { ItemMark, useItemMarks } from "./ItemMark";
import { ShiftsPanel } from "./ShiftsPanel";

const TREE = "/work/lamp/.nightshift/worktrees/night";
const paused = emptyShift("night", { title: "Night lamp", state: SHIFT_STATES.stopped, open: 1, pause: { from: "2026-12-19T21:40:00Z", to: null, why: PAUSE_REASONS.owner, said: null }, leaves: { items: [{ id: "aa11", title: "Wire the lamp." }], decisions: [], findings: 2 } });
const finished = emptyShift("day", { title: "Day lamp", state: SHIFT_STATES.ended, ticked: 1, leaves: { items: [], decisions: [], findings: 0 } });
const preview = (over: Partial<ShiftDeletePreview> = {}): ShiftDeletePreview => ({
  name: "2026-12-19-night-lamp",
  title: "Night lamp",
  atWork: null,
  worktrees: [{ path: TREE, branch: "shift/night", uncommitted: ["loose.txt"] }],
  branches: [{ name: "shift/night", merged: false, into: null, commitsLost: 3 }, { name: "shift/lamp", merged: true, into: "main", commitsLost: 0 }],
  stays: [],
  ...over,
});

afterEach(() => vi.unstubAllGlobals());

describe("closing a paused shift from the list", () => {
  /** Lists the shifts, answers the preview, and keeps what each POST sent. */
  const list = (held: ShiftDeletePreview, answer: () => Response = () => Response.json({ outcome: "deleted", shiftId: "night" })) => {
    const sent: { url: string; body: unknown }[] = [];
    stubFetch(({ url, method, body }) => {
      if (method === "POST") {
        sent.push({ url, body });
        return answer();
      }
      if (url.endsWith("/delete-preview")) return Response.json(held);
      return url === "/api/projects/p1/shifts" ? Response.json({ shifts: [paused, finished] }) : new Response(null, { status: HTTP_STATUS.notFound });
    });
    renderWithProviders(<MemoryRouter><ShiftsPanel projectId="p1" /></MemoryRouter>);
    return sent;
  };
  const openDelete = async () => {
    await userEvent.click(await screen.findByRole("button", { name: "More for Night lamp" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Delete the shift" }));
    return within(await screen.findByRole("dialog"));
  };

  it("gives only the paused shift the menu, and Archive anyway asks about its open work", async () => {
    list(preview());
    expect(await screen.findAllByTestId("paused-menu")).toHaveLength(1);
    await userEvent.click(screen.getByRole("button", { name: "More for Night lamp" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Archive anyway" }));
    expect(within(await screen.findByRole("dialog")).getByText("Wire the lamp.")).toBeInTheDocument();
  });

  it("deletes the shift alone once its name is typed, with nothing ticked", async () => {
    const sent = list(preview());
    const dialog = await openDelete();
    const go = await dialog.findByRole("button", { name: "Delete the shift" });
    expect(go).toBeDisabled();
    for (const box of dialog.getAllByRole("checkbox")) expect(box).not.toBeChecked();
    await userEvent.type(dialog.getByRole("textbox"), "Night");
    expect(go).toBeDisabled();
    await userEvent.type(dialog.getByRole("textbox"), " lamp");
    await userEvent.click(go);
    await waitFor(() => { expect(sent).toEqual([{ url: "/api/projects/p1/shifts/night/delete", body: { name: "2026-12-19-night-lamp", worktrees: [], uncommitted: [], branches: [], shownUncommitted: [] } }]); });
    await waitFor(() => { expect(screen.queryByRole("dialog")).toBeNull(); });
  });

  it("lets a worktree go only with its uncommitted work, a branch only with its worktree, and names the files it showed", async () => {
    const sent = list(preview());
    const dialog = await openDelete();
    const tree = await dialog.findByRole("checkbox", { name: "Delete the worktree" });
    const [first] = dialog.getAllByTestId("delete-branch");
    if (first === undefined) throw new Error("no branch is offered");
    const branch = within(first).getByRole("checkbox");
    const work = dialog.getByRole("checkbox", { name: "Delete the uncommitted work" });
    expect(dialog.getByText(/loose\.txt/)).toBeInTheDocument();
    expect(tree).toBeDisabled();
    expect(branch).toBeDisabled();
    await userEvent.click(work);
    await userEvent.click(tree);
    await userEvent.click(branch);
    expect(branch).toBeChecked();
    // Keeping the uncommitted work after all keeps the worktree, and the branch it is on.
    await userEvent.click(work);
    expect(tree).not.toBeChecked();
    expect(branch).not.toBeChecked();
    await userEvent.click(work);
    await userEvent.type(dialog.getByRole("textbox"), "Night lamp");
    await userEvent.click(dialog.getByRole("button", { name: "Delete the shift" }));
    await waitFor(() => { expect(sent.map(({ body }) => body)).toEqual([{ name: "2026-12-19-night-lamp", worktrees: [TREE], uncommitted: [TREE], branches: ["shift/night"], shownUncommitted: [{ path: TREE, files: ["loose.txt"] }] }]); });
  });

  it("offers no box for what the shift does not have, and stays open with the reason when it is refused", async () => {
    list(preview({ worktrees: [], branches: [] }), () => Response.json({ error: SHIFT_ERROR_CODES.actionFailed, detail: "the shift is at work; stop it first" }, { status: HTTP_STATUS.conflict }));
    const dialog = await openDelete();
    await userEvent.type(await dialog.findByRole("textbox"), "Night lamp");
    expect(dialog.queryByRole("checkbox")).toBeNull();
    await userEvent.click(dialog.getByRole("button", { name: "Delete the shift" }));
    expect(await within(await dialog.findByTestId("dialog-footer")).findByRole("alert")).toBeInTheDocument();
    expect(dialog.getByRole("textbox")).toHaveValue("Night lamp");
  });
});

describe("the owner's own word about an item", () => {
  const item = (over: Partial<ShiftItem> = {}): ShiftItem => ({ number: 1, id: "aa11", title: "Wire the lamp.", state: ITEM_STATES.open, closing: null, ownerMarked: false, receiptId: null, criteria: [], builder: null, ...over });
  const Mark = ({ shift }: Readonly<{ shift: ShiftDetail }>) => {
    useItemMarks("p1", shift);
    return shift.items.map((each) => <ItemMark key={each.id} shift={shift} item={each} />);
  };
  const show = (shift: ShiftDetail) => {
    const sent: unknown[] = [];
    stubFetch(({ url, method, body }) => {
      if (method !== "POST") return new Response(null, { status: HTTP_STATUS.notFound });
      sent.push([url, body]);
      return Response.json({ outcome: "marked", shiftId: "night" });
    });
    renderWithProviders(<Mark shift={shift} />);
    return sent;
  };

  it("marks an open item of a paused shift as already done", async () => {
    const sent = show({ ...paused, items: [item()] });
    await userEvent.click(screen.getByRole("button", { name: "Mark as already done" }));
    await waitFor(() => { expect(sent).toEqual([["/api/projects/p1/shifts/night/items/aa11/already-done", { takeBack: false }]]); });
  });

  it("takes the mark back, also when it was the last item and the shift is finished", async () => {
    const sent = show({ ...finished, id: "night", items: [item({ closing: ITEM_CLOSINGS.alreadyDone, ownerMarked: true })] });
    await userEvent.click(screen.getByRole("button", { name: "Not done after all" }));
    await waitFor(() => { expect(sent).toEqual([["/api/projects/p1/shifts/night/items/aa11/already-done", { takeBack: true }]]); });
  });

  it.each<[string, ShiftDetail]>([
    ["a running shift", { ...paused, state: SHIFT_STATES.armed, items: [item()] }],
    ["an item an agent ticked", { ...paused, items: [item({ state: ITEM_STATES.ticked })] }],
    ["an archived shift", { ...finished, archive: "night", items: [item({ closing: ITEM_CLOSINGS.alreadyDone, ownerMarked: true })] }],
  ])("has no button for %s", (_, shift) => {
    show(shift);
    expect(screen.queryByRole("button")).toBeNull();
  });
});
