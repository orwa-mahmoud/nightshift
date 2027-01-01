import { ITEM_OWN_PARTS, ITEM_SECTIONS, ITEM_STATES, type ItemChanges, SHIFT_STATES, type ShiftItem } from "@contracts/shifts";
import { TIMELINE_KINDS } from "@contracts/timeline";
import { cleanup, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { createMemoryRouter, RouterProvider } from "react-router";
import { afterEach, describe, expect, it, vi } from "vitest";
import { NO_CATALOGS, stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { emptyShift } from "../../../test/shift";
import { SHIFTS_PAGE_PATHS } from "./paths";
import { ShiftPage } from "./ShiftPage";

const item = (number: number, id: string, title: string, over: Partial<ShiftItem> = {}): ShiftItem => ({
  number, id, title, state: ITEM_STATES.ticked, closing: null, ownerMarked: false, receiptId: null, criteria: [], builder: null, created: "2027-01-01T08:00:00Z", modified: "2027-01-01T08:00:00Z",
  sections: [{ part: ITEM_SECTIONS.what, name: null, text: "- Solder it." }, { part: ITEM_SECTIONS.commit, name: null, text: "feat: a lamp" }, { part: ITEM_SECTIONS.setup, name: null, text: "- Touches: lamp" }], ...over,
});
const LAMP = item(1, "aa11", "Wire the lamp", { changes: 2, changedLater: true, modified: "2027-01-01T10:00:00Z", modifiedBy: "hand" });
const BASE = item(2, "bb22", "Cut the base");
const CHANGES: ItemChanges = {
  changes: [
    { by: "hand", at: "2027-01-01T10:00:00Z", places: null, isSameText: false, parts: [{ part: ITEM_SECTIONS.what, name: null, before: "- Solder one lamp.", after: "- Solder two lamp." }] },
    { by: "Sam", at: "2027-01-01T09:00:00Z", places: { from: 2, to: 1 }, isSameText: false, parts: [{ part: ITEM_OWN_PARTS.title, name: null, before: "Wire it", after: "Wire the lamp" }] },
  ],
};
const UNKEPT: ItemChanges = { changes: [{ by: null, at: null, places: null, isSameText: false, parts: [{ part: ITEM_SECTIONS.verify, name: null, before: "", after: "It lights." }] }] };

const moment = (id: string, itemId: string) => ({ id, kind: TIMELINE_KINDS.itemChanged, at: "2027-01-01T10:00:00Z", itemId, decisionId: null, title: itemId === LAMP.id ? LAMP.title : BASE.title, role: null, number: null, failed: false, left: null, said: "hand" });

/** Shows the page of a shift with both items, its changes answered with `changes`. */
const show = (section: string, changes = CHANGES) => {
  stubFetch(({ url }) => {
    if (url.includes("/catalogs")) return Response.json(NO_CATALOGS);
    if (url.endsWith("/decisions")) return Response.json({ decisions: [] });
    if (url.endsWith("/items/aa11/changes")) return Response.json(changes);
    if (url.endsWith("/timeline")) return Response.json({ projectId: "p1", shiftId: "night", events: [moment("e1", LAMP.id), moment("e2", BASE.id)], decisions: { parked: 0, answered: 0 }, after: {}, seats: [] });
    if (url.endsWith("/shifts/night")) return Response.json(emptyShift("night", { state: SHIFT_STATES.ended, items: [LAMP, BASE] }));
    return new Response(null, { status: 204 });
  });
  renderWithProviders(<RouterProvider router={createMemoryRouter([{ path: SHIFTS_PAGE_PATHS.shift, element: <ShiftPage /> }], { initialEntries: [`/projects/p1/shifts/night?section=${section}`] })} />);
};
const openItem = async (title: string) => {
  show("items");
  await userEvent.click(await screen.findByRole("button", { name: new RegExp(title) }));
  return within(await screen.findByTestId("item-window"));
};
const parts = (view: Pick<typeof screen, "getByRole">) => within(view.getByRole("navigation", { name: "Parts of the plan" })).getAllByRole("button").map((button) => button.textContent);
const isOpen = async () => { await waitFor(() => { expect(screen.getByRole("button", { name: /^Changes/ })).toHaveAttribute("aria-current", "true"); }); };
const press = {
  mouse: (target: HTMLElement) => userEvent.click(target),
  keyboard: async (target: HTMLElement) => {
    target.focus();
    expect(target).toHaveFocus();
    await userEvent.keyboard("{Enter}");
  },
};

afterEach(() => vi.unstubAllGlobals());

describe("what changed in an item since its shift began", () => {
  it("lists each change under the commit message, the newest first, with its time, its author and its own words", async () => {
    const view = await openItem("Wire the lamp");
    expect(parts(view)).toEqual(["What to build", "Commit message", "Changes2", "How it is worked"]);
    await userEvent.click(view.getByRole("button", { name: /^Changes/ }));
    const [newest, oldest] = await view.findAllByTestId("item-change");
    expect(newest).toHaveTextContent(/2027.*edited in the files/);
    expect(newest).toHaveTextContent("What to build");
    expect(newest?.querySelector("del")).toHaveTextContent("one");
    expect(newest?.querySelector("ins")).toHaveTextContent("two");
    expect(oldest).toHaveTextContent(/2027.*by Sam/);
    expect(oldest).toHaveTextContent("Moved from place 2 to place 1");
    expect(oldest?.querySelector("del")).toHaveTextContent("it");
    expect(oldest?.querySelector("ins")).toHaveTextContent("the lamp");
  });

  it("has no such entry for an item that was never changed, and nothing in the timeline opens one", async () => {
    const view = await openItem("Cut the base");
    expect(parts(view)).toEqual(["What to build", "Commit message", "How it is worked"]);
  });

  it("says that the steps are not known where they were not kept", async () => {
    show("timeline", UNKEPT);
    const entry = await screen.findByRole("button", { name: LAMP.title });
    expect(screen.queryByRole("button", { name: BASE.title })).toBeNull();
    await userEvent.click(entry);
    const change = await screen.findByTestId("item-change");
    expect(change).toHaveTextContent("steps that were not kept");
    expect(change.querySelector("ins")).toHaveTextContent("It lights.");
  });

  it.each(["mouse", "keyboard"] as const)("opens them from the label, the date and the timeline by %s", async (by) => {
    const view = await openItem("Wire the lamp");
    await press[by](view.getByRole("button", { name: "Changed later" }));
    await isOpen();
    await userEvent.click(view.getByRole("button", { name: "What to build" }));
    await press[by](view.getByRole("button", { name: /edited in the files/ }));
    await isOpen();
    cleanup();
    show("timeline");
    await press[by](await screen.findByRole("button", { name: LAMP.title }));
    await isOpen();
  });
});
