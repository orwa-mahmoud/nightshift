import { HTTP_STATUS } from "@contracts/api";
import { ITEM_CLOSINGS, ITEM_STATES, SHIFT_STATES, type ShiftDetail, type ShiftItem } from "@contracts/shifts";
import { TIMELINE_KINDS, type TimelineEvent } from "@contracts/timeline";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router";
import { afterEach, describe, expect, it, vi } from "vitest";
import { NO_CATALOGS, stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { emptyShift } from "../../../test/shift";
import { AddItem } from "./AddItem";
import { type AtWork, NOBODY } from "./at-work";
import { COORDINATOR, WORKER_STATES } from "./floor/replay";
import { ItemActions } from "./ItemActions";
import { ItemMenu } from "./ItemMenu";
import { LaterRibbon } from "./LaterRibbon";
import { ShiftMoments } from "./ShiftMoments";

const item = (number: number, title: string, over: Partial<ShiftItem> = {}): ShiftItem => ({
  number, id: `id${String(number)}`, title, state: ITEM_STATES.open, closing: null, ownerMarked: false, receiptId: null, criteria: [], builder: null, revision: `r${String(number)}`, what: "- Solder it.", ...over,
});
const DONE = item(1, "Cut the base", { state: ITEM_STATES.ticked });
const WIRE = item(2, "Wire the lamp");
const PAINT = item(3, "Paint it");
const running = (over: Partial<ShiftDetail> = {}): ShiftDetail => emptyShift("night", { state: SHIFT_STATES.armed, items: [DONE, WIRE, PAINT], itemFields: ["verify"], ...over });
const holding = (role: "builder" | typeof COORDINATOR): AtWork => ({ ...NOBODY, agents: [{ id: "b", role, number: null, itemId: WIRE.id, state: WORKER_STATES.working }] });

afterEach(() => vi.unstubAllGlobals());

/** Shows `ui` with the actions behind it, and keeps what each change sent. */
const show = (ui: React.ReactNode, answer: () => Response = () => Response.json(running())) => {
  const sent: { url: string; body: unknown }[] = [];
  stubFetch(({ url, method, body }) => {
    if (method === "POST") {
      sent.push({ url, body });
      return answer();
    }
    if (url.includes("/catalogs")) return Response.json(NO_CATALOGS);
    if (url.endsWith("/plans")) return Response.json({ plans: [{ key: "later", name: "Later" }] });
    return new Response(null, { status: HTTP_STATUS.notFound });
  });
  renderWithProviders(<MemoryRouter><ItemActions />{ui}</MemoryRouter>);
  return sent;
};
const choose = async (name: string) => {
  await userEvent.click(await screen.findByTestId("item-menu"));
  await userEvent.click(await screen.findByRole("menuitem", { name }));
};
const EDIT = "/api/projects/p1/shifts/night/items";

describe("changing the items of a started shift", () => {
  it("offers nothing for an item that is done, and nothing once the shift is over", () => {
    show(
      <>
        <ItemMenu projectId="p1" shift={running()} item={DONE} work={NOBODY} />
        <ItemMenu projectId="p1" shift={running()} item={{ ...WIRE, closing: ITEM_CLOSINGS.notNeeded }} work={NOBODY} />
        <ItemMenu projectId="p1" shift={running({ state: SHIFT_STATES.ended })} item={WIRE} work={NOBODY} />
        <AddItem projectId="p1" shift={running({ state: SHIFT_STATES.ended })} />
      </>,
    );
    expect(screen.queryByRole("button")).toBeNull();
  });

  it("moves an item past open ones only, never in front of one that is done", async () => {
    const sent = show(<ItemMenu projectId="p1" shift={running()} item={WIRE} work={NOBODY} />);
    await userEvent.click(await screen.findByTestId("item-menu"));
    expect(await screen.findByRole("menuitem", { name: "Move up" })).toBeDisabled();
    await userEvent.click(screen.getByRole("menuitem", { name: "Move down" }));
    await waitFor(() => { expect(sent).toEqual([{ url: EDIT, body: { op: "move", item: "id2", place: 3 } }]); });
  });

  it("names who works on the item and takes them off it only after a yes", async () => {
    const sent = show(<ItemMenu projectId="p1" shift={running()} item={WIRE} work={holding("builder")} />);
    await choose("Remove");
    const dialog = within(await screen.findByRole("dialog"));
    expect(dialog.getByTestId("taken-off")).toHaveTextContent("Builder");
    expect(sent).toEqual([]);
    await userEvent.click(dialog.getByRole("button", { name: "Remove" }));
    await waitFor(() => { expect(sent).toEqual([{ url: EDIT, body: { op: "remove", item: "id2", revision: "r2", takeOff: true } }]); });
  });

  it("says that the Coordinator goes on rather than being stopped", async () => {
    show(<ItemMenu projectId="p1" shift={running()} item={WIRE} work={holding(COORDINATOR)} />);
    await choose("Remove");
    const dialog = within(await screen.findByRole("dialog"));
    expect(dialog.getByTestId("goes-on")).toBeInTheDocument();
    expect(dialog.queryByTestId("taken-off")).toBeNull();
  });

  it("sends an item nobody works on to a draft at once", async () => {
    const sent = show(<ItemMenu projectId="p1" shift={running()} item={WIRE} work={NOBODY} />);
    await choose("Move to a draft");
    await waitFor(() => { expect(sent).toEqual([{ url: `${EDIT}/to-plan`, body: { item: "id2", draft: true } }]); });
  });

  it("sends an item to a plan by its name", async () => {
    const sent = show(<ItemMenu projectId="p1" shift={running()} item={WIRE} work={NOBODY} />);
    await choose("Move to a plan");
    const dialog = within(await screen.findByRole("dialog"));
    await userEvent.click(await dialog.findByRole("combobox", { name: "Plan" }));
    await userEvent.click(await screen.findByRole("option", { name: /Later/ }));
    await userEvent.click(dialog.getByRole("button", { name: "Move it" }));
    await waitFor(() => { expect(sent.at(-1)?.body).toEqual({ item: "id2", newPlan: "Later" }); });
  });

  it("edits only what was changed, and shows the reason when it is refused", async () => {
    const sent = show(<ItemMenu projectId="p1" shift={running()} item={WIRE} work={NOBODY} />, () => Response.json({ error: "refused", detail: "This item is done." }, { status: HTTP_STATUS.conflict }));
    await choose("Edit the item");
    const dialog = within(await screen.findByRole("dialog"));
    const title = await dialog.findByRole("textbox", { name: "Title" });
    await userEvent.clear(title);
    await userEvent.type(title, "Wire both lamps");
    await userEvent.click(dialog.getByRole("button", { name: "Save" }));
    await waitFor(() => { expect(sent).toEqual([{ url: EDIT, body: { op: "change", item: "id2", title: "Wire both lamps", revision: "r2" } }]); });
    expect(await dialog.findByRole("alert")).toBeInTheDocument();
  });

  it("adds an item before one that is open, or last", async () => {
    const sent = show(<AddItem projectId="p1" shift={running()} />);
    await userEvent.click(screen.getByRole("button", { name: "Add an item" }));
    const dialog = within(await screen.findByRole("dialog"));
    await userEvent.type(await dialog.findByRole("textbox", { name: "Title" }), "Test it");
    await userEvent.click(dialog.getByRole("combobox", { name: "Place" }));
    expect(screen.queryByRole("option", { name: /Cut the base/ })).toBeNull();
    await userEvent.click(await screen.findByRole("option", { name: /Paint it/ }));
    await userEvent.click(dialog.getByRole("button", { name: /^Add/ }));
    await waitFor(() => { expect(sent).toEqual([{ url: EDIT, body: { op: "add", title: "Test it", place: 3 } }]); });
  });
});

describe("what a change leaves on the page", () => {
  it("marks an item added later, one changed later, and no other", () => {
    show(<><LaterRibbon item={{ ...WIRE, addedLater: true }} /><LaterRibbon item={{ ...WIRE, changedLater: true }} /><LaterRibbon item={WIRE} /></>);
    expect(screen.getAllByTestId("later-ribbon").map((ribbon) => ribbon.dataset.kind)).toEqual(["added", "changed"]);
  });

  it("shows in the timeline who moved an item and links to where it went", () => {
    const moment = (id: string, wentTo: TimelineEvent["wentTo"]): TimelineEvent => ({ id, kind: TIMELINE_KINDS.itemMoved, at: "2026-12-29T10:00:00Z", itemId: "gone", decisionId: null, title: "Wire the lamp", role: null, number: null, failed: false, left: null, said: "Sam", ...(wentTo === undefined ? {} : { wentTo }) });
    show(<ShiftMoments projectId="p1" shift={running()} events={[moment("a", { kind: "plan", id: "later", name: "Later" }), moment("b", { kind: "draft", id: "d1", name: "Wire the lamp" })]} decisions={{ decisions: [], missing: [], moved: new Map(), isPending: false, error: null, hasData: true, refetch: () => undefined }} empty="" onOpenDecision={() => undefined} />);
    expect(screen.getAllByTestId("list-change")[0]).toHaveTextContent("Sam");
    expect(screen.getAllByRole("link").map((link) => link.getAttribute("href"))).toEqual(["/projects/p1/plans/later", "/projects/p1?tab=drafts&highlight=draft%3Ad1"]);
  });
});
