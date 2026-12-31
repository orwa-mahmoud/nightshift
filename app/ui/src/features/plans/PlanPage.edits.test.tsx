import { ERROR_CODES, HTTP_STATUS } from "@contracts/api";
import { CATALOG_SOURCES, type CatalogEntry, type CatalogsResponse } from "@contracts/catalogs";
import type { Plan, PlanEdit, PlanItem } from "@contracts/plans";
import { ITEM_STATES, SETTINGS_PLAN } from "@contracts/plans";
import { RECEIPT_STATUSES } from "@contracts/catalog";
import { clickCall } from "@shared/catalog/context";
import { ActionCatalog } from "@shared/catalog/catalog";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { createMemoryRouter, RouterProvider } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { agentOf, overviewOf } from "../../../test/agents";
import { NO_PERMISSIONS, holdRequests, stubFetch } from "../../../test/fetch-stub";
import { openLine } from "../../../test/item-lines";
import { NOTHING_LACKS, NO_PARTS, NO_ROLES, NO_TEMPLATES, NO_WORK, planAgent } from "../../../test/plans";
import { renderWithProviders } from "../../../test/render";
import { ruleSetting, settingsAnswer } from "../../../test/rule-settings";
import { PLAN_ACTIONS } from "./action-keys";
import { PlanActions } from "./PlanActions";
import { PlanPage } from "./PlanPage";

const item = (number: number, id: string, title: string, over: Partial<PlanItem> = {}): PlanItem => ({ id, number, title, body: "", state: ITEM_STATES.open, builder: null, review: [], reviewing: null, reviewRounds: null, reviewMessage: null, fallback: [], competition: null, priority: null, ...NO_PARTS, ...over });

const kind = (key: string, title: string): CatalogEntry => ({ key, title, description: "", when: "", facts: [], source: CATALOG_SOURCES.shipped, sourceLabel: null, forAll: true, replaced: [], hiddenFor: [], location: `/plugin/${key}.md` });

const EVIDENCE: CatalogsResponse = { catalogs: [{ name: "evidence", factNames: ["files", "min", "type"], ordered: false, ready: false, entries: [kind("ui", "Pictures of the screen"), kind("tests", "Test report")], groups: [], problems: [] }] };

let plan: Plan;
let edits: PlanEdit[];
/** The settings changed, each with the plan it was changed on. */
let changes: { readonly plan: string | null; readonly change: unknown }[];

const json = (body: unknown, status = 200) => Response.json(body, { status });
const only = (): PlanItem => plan.items[0] ?? item(0, "", "");

/** The plan after an edit, as the server writes the ones these tests make. */
const edited = (edit: PlanEdit): Response => {
  const now = "item" in edit ? plan.items.find((each) => each.id === edit.item) : undefined;
  if (edit.op === "change" && edit.revision !== undefined && edit.revision !== now?.revision) return json({ error: ERROR_CODES.planChanged, now: `- [ ] **${now?.title ?? ""}**` }, HTTP_STATUS.conflict);
  edits.push(edit);
  if (edit.op === "change") {
    const parts = Object.fromEntries(Object.entries(edit).filter(([name]) => !["op", "item", "revision"].includes(name)));
    plan = { ...plan, items: plan.items.map((each) => (each === now ? { ...each, ...parts, revision: `${each.revision}+` } : each)), lacks: [] };
  }
  if (edit.op === "add") plan = { ...plan, items: [...plan.items, item(plan.items.length + 1, "ne1w", edit.title)] };
  return json({ plan, itemId: edit.op === "add" ? "ne1w" : now?.id ?? null });
};

const start = () => {
  const catalog = new ActionCatalog();
  const router = createMemoryRouter([{ path: "/projects/:projectId/plans/:planKey", element: <><PlanActions /><PlanPage /></> }], { initialEntries: ["/projects/p1/plans/evening"] });
  renderWithProviders(<RouterProvider router={router} />, { catalog });
  return { catalog };
};

const field = (name: string) => screen.findByRole("textbox", { name });

describe("writing a plan on its page", () => {
  beforeEach(() => {
    edits = [];
    changes = [];
    plan = {
      key: "evening", name: "Evening", path: null, updated: null, contract: "# Evening\n", gates: [], roles: NO_ROLES, record: null, ...NOTHING_LACKS,
      items: [item(1, "la1p", "Light the lamp.", { what: "- Make it shine." }), item(2, "be2l", "Ring the bell.", { builder: { host: "codex" } })],
      sections: [], gatesText: { heading: "", text: "", revision: "g1" },
      lacks: [{ kind: "missing", items: [2], waitsFor: 9 }, { kind: "evidence", items: [1, 2] }, { kind: "gates", items: [] }],
    };
    stubFetch(({ url, method, body }) => {
      if (url.includes("/permissions?")) return json(NO_PERMISSIONS);
      if (method === "POST" && url.endsWith("/edits")) return edited(body as PlanEdit);
      if (url.includes("/settings?")) {
        if (method === "POST") changes.push({ plan: new URL(url, "http://app").searchParams.get(SETTINGS_PLAN), change: body });
        return json(settingsAnswer([ruleSetting("shift.commit")]));
      }
      if (url.endsWith("/start-options")) return json({ branch: null, branches: [], settings: [], coordinator: { host: "claude", model: "", effort: "" }, changed: [] });
      if (url.endsWith("/contract-templates")) return json(NO_TEMPLATES);
      if (url.startsWith("/api/councils")) return json({ councils: [] });
      if (url === "/api/projects") return json({ listPath: "", projects: [{ id: "p1", name: "harbor", path: "/work/harbor", state: "ready" }] });
      if (url === "/api/agents") return json(overviewOf(["claude", "codex"]));
      if (url === "/api/agents/codex") return json({ ...agentOf("codex", ["gpt-5"]), connection: "none" });
      if (url === "/api/agents/claude") return json(agentOf("claude", ["opus"]));
      if (url.endsWith("/plans/evening/agents")) return json({ agents: [planAgent("coordinator", "claude"), planAgent("any-builder", "codex", { number: 1 })], misread: [] });
      if (url.endsWith("/work")) return json({ work: { ...NO_WORK, asksFirst: [{ host: "codex", file: "/home/mina/.codex/config.toml" }, { host: "cursor", file: "/home/mina/.cursor/cli-config.json" }] } });
      if (url.endsWith("/agent-defaults")) return json({ agents: { coordinator: { host: "" }, builder: { host: "" }, reviewer: { host: "" } } });
      if (url.endsWith("/catalogs")) return json(EVIDENCE);
      if (url.endsWith("/labels")) return json({ priorities: [], tags: [] });
      return json({ plan });
    });
  });
  afterEach(() => vi.unstubAllGlobals());

  it("says what is missing, and one click opens where it is written", async () => {
    start();
    await userEvent.click(within(await screen.findByTestId("plan-lacks-line")).getByRole("button"));
    const lacks = await screen.findByTestId("plan-lacks");
    expect(await within(lacks).findByTestId("asks-first")).toHaveTextContent("/home/mina/.codex/config.toml");
    await waitFor(() => { expect(within(lacks).getByTestId("try-agent")).toHaveAttribute("data-standing", "signed-out"); });
    expect(lacks).toHaveTextContent("Item 2 waits for item 9, which is not in the plan.");
    expect(lacks).not.toHaveTextContent("verif");
    const shows = within(lacks).getAllByTestId("plan-lack").find((row) => row.textContent.includes("Missing evidence requirements"));
    if (shows === undefined) throw new Error("no row about evidence");
    await userEvent.click(within(shows).getByRole("button", { name: "Item 1" }));
    const what = await field("In your own words");
    expect(what).toHaveFocus();
    await userEvent.type(what, "a picture");
    await userEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => { expect(edits).toEqual([{ op: "change", item: "la1p", shows: { kinds: [], words: "a picture" }, revision: "r1" }]); });
    await waitFor(() => { expect(screen.queryByTestId("plan-item-editor")).toBeNull(); });
  });

  it("offers the parts of the plan item template in use, and keeps the ones an item already holds", async () => {
    const offered = () => ["What to build", "How it is checked", "What shows it", "Commit message"].filter((name) => within(screen.getByTestId("plan-item-editor")).queryByRole("textbox", { name }) !== null);
    plan = { ...plan, items: [item(1, "la1p", "Light the lamp.", { what: "- Make it shine.", commit: "feat: light" })] };
    start();
    await userEvent.click(await screen.findByRole("button", { name: "Add an item" }));
    await field("Title");
    expect(offered()).toEqual(["What to build"]);
    await userEvent.click(within(screen.getByTestId("plan-item-editor")).getByRole("button", { name: "Cancel" }));
    await userEvent.click(await screen.findByRole("button", { name: "Edit the item: Light the lamp." }));
    await field("Title");
    expect(offered()).toEqual(["What to build", "Commit message"]);
  });

  it("gives the focus back to the button whose place a form took", async () => {
    start();
    for (const name of ["Add an item", "Edit the item: Light the lamp."]) {
      await userEvent.click(await screen.findByRole("button", { name }));
      await field("Title");
      await userEvent.click(within(screen.getByTestId("plan-item-editor")).getByRole("button", { name: "Cancel" }));
      await waitFor(() => { expect(screen.getByRole("button", { name })).toHaveFocus(); });
    }
  });

  it("offers the parts the owner's own template lists, in its order", async () => {
    plan = { ...plan, itemFields: ["commit", "verify"] };
    start();
    await userEvent.click(await screen.findByRole("button", { name: "Add an item" }));
    await field("Title");
    const boxes = within(screen.getByTestId("plan-item-editor")).getAllByRole("textbox");
    expect(boxes.slice(1)).toEqual([await field("What to build"), await field("Commit message"), await field("How it is checked")]);
  });

  it("sets the soft and the hard limit of an item as numbers, and refuses a soft one above the hard one", async () => {
    const limits = { soft: { seconds: 1800, tokens: null }, hard: { seconds: 2700, tokens: 2_000_000 } };
    plan = { ...plan, items: [item(1, "la1p", "Light the lamp.", { budget: "soft 30m, hard 45m / 2M tokens", limits })] };
    start();
    const card = await screen.findByTestId("plan-item");
    await openLine(card, "Budget");
    const soft = within(card).getByRole("textbox", { name: "Soft limit: working time" });
    expect(soft).toHaveValue("30 minutes");
    await userEvent.clear(soft);
    await userEvent.type(soft, "60");
    expect(within(card).getByRole("button", { name: "Save" })).toBeDisabled();
    await userEvent.clear(soft);
    await userEvent.type(within(card).getByRole("textbox", { name: "Hard limit: tokens" }), "{Backspace}");
    await userEvent.clear(within(card).getByRole("textbox", { name: "Hard limit: tokens" }));
    await userEvent.click(within(card).getByRole("button", { name: "Save" }));
    await waitFor(() => { expect(edits).toEqual([{ op: "change", item: "la1p", limits: { soft: { seconds: null, tokens: null }, hard: { seconds: 2700, tokens: null } }, revision: "r1" }]); });
  });

  it("sets what shows an item by the kinds of the catalog, and keeps the words written beside them", async () => {
    plan = { ...plan, items: [item(1, "la1p", "Light the lamp.", { evidence: "kind: ui · the lamp, lit", shows: { kinds: ["ui"], words: "the lamp, lit" } })] };
    start();
    const card = await screen.findByTestId("plan-item");
    await openLine(card, "What shows it");
    await userEvent.click(within(card).getByRole("combobox", { name: "Kinds of evidence" }));
    await userEvent.click(await screen.findByRole("option", { name: /^Test report/ }));
    await userEvent.click(within(card).getByRole("button", { name: "Save" }));
    await waitFor(() => { expect(edits).toEqual([{ op: "change", item: "la1p", shows: { kinds: ["ui", "tests"], words: "the lamp, lit" }, revision: "r1" }]); });
  });

  it("goes on from a new item to who works on it", async () => {
    start();
    await userEvent.click(await screen.findByRole("button", { name: "Add an item" }));
    await userEvent.type(await field("Title"), "Row out.");
    await userEvent.click(screen.getByRole("button", { name: "Add and choose who works" }));
    await waitFor(() => { expect(edits).toEqual([{ op: "add", title: "Row out." }]); });
    const added = await waitFor(() => {
      const last = screen.getAllByTestId("plan-item")[2];
      if (last === undefined) throw new Error("the item is not in the plan yet");
      return last;
    });
    expect(await within(added).findByRole("combobox", { name: "Agent and model of Builder" })).toBeInTheDocument();
  });

  it("shows both when the item changed in an editor meanwhile, and writes over it only when the person says so", async () => {
    const { catalog } = start();
    await userEvent.click(await screen.findByRole("button", { name: "Edit the item: Light the lamp." }));
    await userEvent.clear(await field("Title"));
    await userEvent.type(await field("Title"), "Light both lamps");
    plan = { ...plan, items: plan.items.map((each) => (each.id === "la1p" ? { ...each, what: "- Make it shine all night.", revision: "r2" } : each)) };
    await userEvent.click(screen.getByRole("button", { name: "Save" }));
    const both = await screen.findByTestId("changed-since");
    expect(both).toHaveTextContent("Make it shine all night.");
    expect(await field("Title")).toHaveValue("Light both lamps");
    expect(edits).toEqual([]);
    expect(only().title).toBe("Light the lamp.");
    await userEvent.click(within(both).getByRole("button", { name: "Keep mine" }));
    await userEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => { expect(edits).toEqual([{ op: "change", item: "la1p", title: "Light both lamps", revision: "r2" }]); });

    // An agent that read the item before that change is told what it says now.
    const late = await catalog.execute(clickCall(PLAN_ACTIONS.change, { projectId: "p1", planKey: "evening", item: "la1p", verify: "x", revision: "r1" }));
    expect(late).toMatchObject({ status: RECEIPT_STATUSES.failed, code: "plan-changed", said: expect.stringContaining("Light both lamps") as unknown });
  });

  it("keeps the words of an item someone else takes out of the plan, to add it again", async () => {
    const { catalog } = start();
    await userEvent.click(await screen.findByRole("button", { name: "Edit the item: Light the lamp." }));
    await userEvent.type(await field("What to build"), " All night.");
    plan = { ...plan, items: plan.items.slice(1) };
    await catalog.execute(clickCall(PLAN_ACTIONS.change, { projectId: "p1", planKey: "evening", item: "be2l", verify: "x" }));
    const lost = within(await screen.findByTestId("lost-item"));
    expect(await field("What to build")).toHaveValue("- Make it shine. All night.");
    edits = [];
    await userEvent.click(lost.getByRole("button", { name: "Add an item" }));
    await waitFor(() => { expect(edits).toEqual([expect.objectContaining({ op: "add", title: "Light the lamp.", what: "- Make it shine. All night." })]); });
    await waitFor(() => { expect(screen.queryByTestId("lost-item")).toBeNull(); });
  });

  it("offers each setting of the plan's shift once, and changes it on this plan alone", async () => {
    start();
    await userEvent.click(await screen.findByRole("radio", { name: "Settings" }));
    await userEvent.click(await screen.findByRole("switch", { name: "Commit the work" }));
    await waitFor(() => { expect(changes).toEqual([{ plan: "evening", change: { name: "shift.commit", value: false } }]); });
  });

  it("sets how the run works as it starts, each choice saying where it comes from and what it does", async () => {
    plan = { ...plan, shift: { checks: { value: { kind: "never", count: null }, source: "built-in" }, questions: { value: { ask: true, minutes: 10, onTimeout: "defer" }, source: "project" }, hours: { value: 5, source: "plan" }, commit: { value: true, source: "built-in" }, push: { value: false, source: "built-in" }, bugs: { value: true, source: "built-in" } } };
    start();
    await userEvent.click(await screen.findByRole("button", { name: "Start this plan" }));
    await userEvent.click(within(await screen.findByTestId("start-dialog")).getByRole("button", { name: "Change: How the shift works" }));
    const settings = await screen.findByTestId("shift-settings");
    expect(settings).toHaveTextContent("No check runs.");
    expect(settings).toHaveTextContent("It asks you, waits 10 minutes, then goes on with other work. The project's setting.");
    expect(settings).toHaveTextContent("It starts nothing new after 5 hours, and finishes what is in hand. Set for this shift.");
    await userEvent.click(await within(settings).findByRole("combobox", { name: "When the checks run" }));
    await userEvent.click(await screen.findByRole("option", { name: "After every so many items" }));
    await waitFor(() => { expect(edits[0]).toEqual({ op: "shift", checks: { kind: "items", count: 3 } }); });
    await userEvent.clear(within(settings).getByRole("textbox", { name: "Hours" }));
    await userEvent.type(within(settings).getByRole("textbox", { name: "Hours" }), "8{Enter}");
    await waitFor(() => { expect(edits[1]).toEqual({ op: "shift", hours: 8 }); });
  });

  it("says what a number takes when it cannot be saved, and never puts the old one back on its own", async () => {
    plan = { ...plan, shift: { checks: { value: null, source: "built-in" }, questions: { value: { ask: false, minutes: null, onTimeout: "default" }, source: "built-in" }, hours: { value: 5, source: "plan" }, commit: { value: true, source: "built-in" }, push: { value: false, source: "built-in" }, bugs: { value: true, source: "built-in" } } };
    start();
    await userEvent.click(await screen.findByRole("button", { name: "Start this plan" }));
    await userEvent.click(within(await screen.findByTestId("start-dialog")).getByRole("button", { name: "Change: How the shift works" }));
    const settings = await screen.findByTestId("shift-settings");
    const hours = await within(settings).findByRole("textbox", { name: "Hours" });
    await userEvent.clear(hours);
    await userEvent.tab();
    expect(await within(settings).findByText("Enter a whole number, 1 or more.")).toBeInTheDocument();
    expect(hours).toHaveValue("");
    expect(edits).toEqual([]);
    await userEvent.type(hours, "8{Enter}");
    await waitFor(() => { expect(edits).toEqual([{ op: "shift", hours: 8 }]); });
  });

  it("adds a section only under a heading the plan does not have yet, and with something under it", async () => {
    plan = { ...plan, sections: [{ heading: "Tides", text: "Mind the tides.", revision: "t1" }] };
    start();
    await userEvent.click(await screen.findByRole("radio", { name: "Contract" }));
    await userEvent.click(screen.getByRole("button", { name: "Add a section" }));
    const editor = within(screen.getByTestId("plan-text-editor"));
    await userEvent.type(await field("Heading"), "tides");
    expect(editor.queryByText(/^There is already a section called/)).toBeNull();
    await userEvent.tab();
    expect(editor.getByText(/^There is already a section called Tides\./)).toBeInTheDocument();
    await userEvent.type(await field("Heading"), " and winds");
    expect(editor.getByRole("button", { name: "Save" })).toBeDisabled();
    await userEvent.type(await field("Text"), "Mind them all.");
    await userEvent.click(editor.getByRole("button", { name: "Save" }));
    await waitFor(() => { expect(edits).toEqual([{ op: "section", heading: "tides and winds", text: "Mind them all." }]); });
  });

  it("changes a section whose heading holds Markdown under the heading the plan writes", async () => {
    plan = { ...plan, contract: "# Evening\n\n## Rules for `main`\n\nKeep it calm.\n", sections: [{ heading: "Rules for `main`", text: "Keep it calm.", revision: "r1" }] };
    start();
    await userEvent.click(await screen.findByRole("radio", { name: "Contract" }));
    await userEvent.click(await screen.findByRole("button", { name: "Change: Rules for main" }));
    expect(await field("Text")).toHaveValue("Keep it calm.");
    await userEvent.type(await field("Text"), " Always.");
    await userEvent.click(within(screen.getByTestId("plan-text-editor")).getByRole("button", { name: "Save" }));
    await waitFor(() => { expect(edits).toEqual([{ op: "section", heading: "Rules for `main`", text: "Keep it calm. Always.", revision: "r1" }]); });
  });

  it("renames, moves and deletes a section, and writes the opening, with the other sections still there to read", async () => {
    const [calm, tides] = [{ heading: "Rules", text: "Keep it calm.", revision: "r1" }, { heading: "Tides", text: "Mind the tides.", revision: "t1" }];
    plan = { ...plan, opening: { heading: "", text: "The pier at night.", revision: "o1" }, sections: [calm, tides] };
    start();
    await userEvent.click(await screen.findByRole("radio", { name: "Contract" }));
    await userEvent.click(await screen.findByRole("button", { name: "Change: Rules" }));
    expect(screen.getAllByTestId("plan-section").map((card) => card.getAttribute("data-heading"))).toEqual(["", "Rules", "Tides"]);
    await userEvent.type(await field("Heading"), " of the pier");
    await userEvent.click(within(screen.getByTestId("plan-text-editor")).getByRole("button", { name: "Save" }));
    await waitFor(() => { expect(edits).toEqual([{ op: "section", heading: "Rules", text: "Keep it calm.", to: "Rules of the pier", revision: "r1" }]); });

    await userEvent.click(await screen.findByRole("button", { name: "Move up: Tides" }));
    await waitFor(() => { expect(edits[1]).toEqual({ op: "move-section", heading: "Tides", place: 1, revision: "t1" }); });

    await userEvent.click(screen.getByRole("button", { name: "Delete: Tides" }));
    const asked = await screen.findByRole("dialog", { name: "Delete the section Tides?" });
    expect(edits).toHaveLength(2);
    await userEvent.click(within(asked).getByRole("button", { name: "Delete" }));
    await waitFor(() => { expect(edits[2]).toEqual({ op: "remove-section", heading: "Tides", revision: "t1" }); });

    expect(screen.queryByRole("button", { name: "Delete: Opening" })).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Change: Opening" }));
    await userEvent.type(await field("Text"), " In fog too.");
    await userEvent.click(within(screen.getByTestId("plan-text-editor")).getByRole("button", { name: "Save" }));
    await waitFor(() => { expect(edits[3]).toEqual({ op: "opening", text: "The pier at night. In fog too.", revision: "o1" }); });
  });

  it("asks before it lets an item go that is typed and not saved", async () => {
    start();
    await userEvent.click(await screen.findByRole("button", { name: "Add an item" }));
    await userEvent.type(await field("Title"), "Sweep the pier");
    await userEvent.click(within(screen.getByTestId("plan-item-editor")).getByRole("button", { name: "Cancel" }));
    await userEvent.click(within(await screen.findByRole("dialog")).getByRole("button", { name: "Cancel" }));
    expect(await field("Title")).toHaveValue("Sweep the pier");
    await userEvent.click(within(screen.getByTestId("plan-item-editor")).getByRole("button", { name: "Cancel" }));
    await userEvent.click(await screen.findByRole("button", { name: "Close without saving" }));
    await waitFor(() => { expect(screen.queryByTestId("plan-item-editor")).toBeNull(); });
    expect(edits).toEqual([]);
  });

  it("takes no words into an item or a section while it is being saved, so none are dropped when it is", async () => {
    start();
    await userEvent.click(await screen.findByRole("button", { name: "Add an item" }));
    await userEvent.type(await field("Title"), "Sweep the pier");
    const release = holdRequests("POST");
    await userEvent.click(within(screen.getByTestId("plan-item-editor")).getByRole("button", { name: "Add an item" }));
    await userEvent.type(await field("Title"), " twice");
    expect(await field("Title")).toHaveValue("Sweep the pier");
    release();
    await waitFor(() => { expect(screen.queryByTestId("plan-item-editor")).toBeNull(); });
    await userEvent.click(await screen.findByRole("radio", { name: "Contract" }));
    await userEvent.click(screen.getByRole("button", { name: "Add a section" }));
    await userEvent.type(await field("Heading"), "Weather");
    await userEvent.type(await field("Text"), "Stop in a storm.");
    const releaseSection = holdRequests("POST");
    await userEvent.click(within(screen.getByTestId("plan-text-editor")).getByRole("button", { name: "Save" }));
    await userEvent.type(await field("Text"), " Or in fog.");
    expect(await field("Text")).toHaveValue("Stop in a storm.");
    releaseSection();
    await waitFor(() => { expect(screen.queryByTestId("plan-text-editor")).toBeNull(); });
  });

  it("keeps the first item being typed when another one is added to the empty plan meanwhile", async () => {
    plan = { ...plan, items: [], lacks: [] };
    const { catalog } = start();
    await userEvent.type(await field("Title"), "Sweep the floor");
    plan = { ...plan, items: [item(1, "la1p", "Light the lamp.")] };
    await catalog.execute(clickCall(PLAN_ACTIONS.change, { projectId: "p1", planKey: "evening", item: "la1p", title: "Light the lamp." }));
    await screen.findByTestId("plan-item");
    expect(screen.getByRole("textbox", { name: "Title" })).toHaveValue("Sweep the floor");
  });

  it("adds, moves and removes items, and writes the gates as commands and plain words", async () => {
    const { catalog } = start();
    await userEvent.click(await screen.findByRole("button", { name: "Add an item" }));
    await userEvent.type(await field("Title"), "Sweep the pier");
    await userEvent.type(await field("What to build"), "- Sweep it clean.");
    await userEvent.click(within(screen.getByTestId("plan-item-editor")).getByRole("button", { name: "Add an item" }));
    await waitFor(() => { expect(edits[0]).toMatchObject({ op: "add", title: "Sweep the pier", what: "- Sweep it clean." }); });

    await userEvent.click(screen.getByRole("button", { name: "More for Ring the bell." }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Move up" }));
    await waitFor(() => { expect(edits[1]).toEqual({ op: "move", item: "be2l", place: 1 }); });
    await userEvent.click(screen.getByRole("button", { name: "More for Ring the bell." }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Remove" }));
    expect(edits).toHaveLength(2);
    await userEvent.click(within(await screen.findByRole("dialog")).getByRole("button", { name: "Remove" }));
    await waitFor(() => { expect(edits[2]).toEqual({ op: "remove", item: "be2l", revision: "r1" }); });

    await userEvent.click(within(screen.getByTestId("plan-lacks-line")).getByRole("button"));
    await userEvent.click(screen.getByRole("button", { name: "Add checks" }));
    await userEvent.type(await field("Gates"), "- `npm test`{Enter}- Read the page once");
    await userEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => { expect(edits[3]).toEqual({ op: "gates", text: "- `npm test`\n- Read the page once", revision: "g1" }); });

    const read = await catalog.execute(clickCall(PLAN_ACTIONS.read, { projectId: "p1", planKey: "evening" }));
    expect(read.result).toMatchObject({ link: "/projects/p1/plans/evening", items: [{ number: 1, id: "la1p", revision: "r1" }, { number: 2 }, { number: 3 }], lacks: plan.lacks });
  });
});
