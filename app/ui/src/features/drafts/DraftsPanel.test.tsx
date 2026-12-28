import type { Draft, DraftsResponse, LabelsResponse } from "@contracts/drafts";
import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { ActionCatalog } from "@shared/catalog/catalog";
import { clickCall } from "@shared/catalog/context";
import { createMemoryRouter, RouterProvider } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { agentOf, overviewOf } from "../../../test/agents";
import { stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { DraftActions } from "./DraftActions";
import { DraftsPanel } from "./DraftsPanel";

const LAMP: Draft = { id: "la1p", kind: "draft", state: "open", title: "Fix the lamp", body: "- Verify: it lights.", priority: "high", tags: ["bug"], after: [], from: "", created: "2026-12-16 10:00 (UTC+04:00)", updated: "2026-12-17T08:00:00Z", plan: "", closed: "", path: ".nightshift/staging/drafts/fix-the-lamp-la1p.md", archivedShift: null };
const GLOW: Draft = { ...LAMP, id: "gl2w", kind: "idea", title: "Make it glow", body: "", priority: null, tags: [], after: ["la1p"], path: ".nightshift/staging/drafts/make-it-glow-gl2w.md" };
const DONE: Draft = { ...LAMP, id: "do3n", state: "planned", title: "Paint the door", plan: "[Spring](../plans/spring.md#ab12)" };
const WAITING: DraftsResponse = { drafts: [LAMP, GLOW, DONE], orders: [{ title: "Bug hunt", body: "- Only the API.", created: "2026-12-10T21:00", hours: "5" }], ordersPath: ".nightshift/staging/work-orders.md" };
const label = (key: string, name: string) => ({ key, name, when: "", color: "red", hidden: false });
const LABELS: LabelsResponse = { priorities: [label("critical", "Critical"), label("high", "High")], tags: [label("bug", "Bug")] };

let sent: { url: string; body: unknown }[];
let refusal: string | null;

const show = (path = "/projects/p1?tab=drafts", catalog = new ActionCatalog()) => {
  const router = createMemoryRouter([{ path: "/projects/:projectId", element: <><DraftActions /><DraftsPanel projectId="p1" /></> }], { initialEntries: [path] });
  renderWithProviders(<RouterProvider router={router} />, { catalog });
  return router;
};
const card = async (draft: Draft) => {
  const cards = await screen.findAllByTestId("draft-card");
  const found = cards.find((each) => each.dataset.draft === draft.id);
  if (found === undefined) throw new Error(`no card for ${draft.title}`);
  return within(found);
};

describe("a project's drafts", () => {
  beforeEach(() => {
    sent = [];
    refusal = null;
    stubFetch(({ url, method, body }) => {
      if (method === "POST") {
        sent.push({ url, body });
        if (refusal !== null) return Response.json({ error: "ns-refused", detail: refusal }, { status: 409 });
        return Response.json(url.endsWith("/drafts-to-plan") ? WAITING : { draft: LAMP });
      }
      if (url.endsWith("/labels")) return Response.json(LABELS);
      if (url.endsWith("/drafts")) return Response.json(WAITING);
      if (url.endsWith("/plans")) return Response.json({ plans: [] });
      return Response.json({});
    });
  });

  afterEach(() => vi.unstubAllGlobals());

  it("lists what waits with its labels and what it waits for, and Hunt's orders with their hours", async () => {
    show();
    expect((await card(LAMP)).getByText("High")).toBeInTheDocument();
    expect((await card(GLOW)).getByTestId("waits-for")).toHaveTextContent("After: Fix the lamp");
    expect(screen.queryByText(DONE.title)).toBeNull();
    const orders = within(screen.getByTestId("work-orders"));
    expect(orders.getByText("Bug hunt")).toBeInTheDocument();
    expect(orders.getByText("5 hours")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Filter" }));
    await userEvent.click(await screen.findByRole("radio", { name: "Planned" }));
    expect(await screen.findByText(DONE.title)).toBeInTheDocument();
  });

  it("narrows to a tag named in the address, and ranks a draft where it is listed", async () => {
    show("/projects/p1?tab=drafts&tags=bug");
    expect((await card(LAMP)).getByText("Bug")).toBeInTheDocument();
    expect(screen.queryByText(GLOW.title)).toBeNull();
    await userEvent.click((await card(LAMP)).getByRole("button", { name: "Priority: High. Change it" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Critical" }));
    await waitFor(() => { expect(sent).toEqual([{ url: "/api/projects/p1/drafts/la1p", body: { priority: "critical" } }]); });
  });

  it("clears every filter and the words with one press, so every draft shows in the order chosen", async () => {
    const router = show("/projects/p1?tab=drafts&tags=bug&q=lamp&sortBy=title&sortDir=desc");
    await card(LAMP);
    await userEvent.click(screen.getByRole("button", { name: "Filter" }));
    await userEvent.click(await screen.findByRole("button", { name: "Clear" }));
    await waitFor(() => { expect(screen.getAllByTestId("draft-card").map((each) => each.dataset.draft)).toEqual([DONE.id, GLOW.id, LAMP.id]); });
    expect(Object.fromEntries(new URLSearchParams(router.state.location.search))).toEqual({ tab: "drafts", state: "all", sortBy: "title", sortDir: "desc" });
  });

  it("keeps the order a person chose when they filter next, and the filter when they sort next", async () => {
    const router = show();
    await card(LAMP);
    await userEvent.click(screen.getByRole("button", { name: "Sort" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Name" }));
    await userEvent.click(screen.getByRole("button", { name: "Filter" }));
    await userEvent.click(await screen.findByRole("radio", { name: "All" }));
    await card(DONE);
    await userEvent.click(screen.getByRole("button", { name: "Sort" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Descending" }));
    await waitFor(() => { expect(Object.fromEntries(new URLSearchParams(router.state.location.search))).toMatchObject({ tab: "drafts", state: "all", sortBy: "title", sortDir: "desc" }); });
    expect(screen.getAllByTestId("draft-card").map((each) => each.dataset.draft)).toEqual([DONE.id, GLOW.id, LAMP.id]);
  });

  it("ranks a draft that has no priority yet", async () => {
    show("/projects/p1?tab=drafts");
    await userEvent.click((await card(GLOW)).getByRole("button", { name: "Set the priority" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Critical" }));
    await waitFor(() => { expect(sent).toEqual([{ url: "/api/projects/p1/drafts/gl2w", body: { priority: "critical" } }]); });
  });

  it("takes the priority a draft has already as done", async () => {
    show("/projects/p1?tab=drafts");
    await userEvent.click((await card(LAMP)).getByRole("button", { name: "Priority: High. Change it" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "High" }));
    await waitFor(() => { expect(screen.queryByRole("menu")).toBeNull(); });
    expect(sent).toEqual([]);
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("starts one conversation on an idea, however often it is pressed, once a slow agent has answered", async () => {
    let answer = (): void => undefined;
    const codex = new Promise<Response>((resolve) => { answer = () => { resolve(Response.json(agentOf("codex"))); }; });
    const posted: string[] = [];
    stubFetch(({ url, method }) => {
      if (method === "POST") {
        posted.push(url);
        return Response.json({ id: "s1" });
      }
      if (url === "/api/agents") return Response.json(overviewOf(["codex"]));
      if (url === "/api/agents/codex") return codex;
      if (url.endsWith("/labels")) return Response.json(LABELS);
      return Response.json(url.endsWith("/drafts") ? WAITING : { sessions: [] });
    });
    show();
    const work = (await card(GLOW)).getByRole("button", { name: "Work it out" });
    await userEvent.click(work);
    await userEvent.click(work);
    expect(screen.queryByText("Install an agent with the Nightshift plugin to work it out in a chat.")).toBeNull();
    answer();
    await waitFor(() => { expect(posted).toEqual(["/api/chat/sessions", "/api/chat/sessions/s1/messages"]); });
  });

  it("writes a new draft with what the person chose", async () => {
    show();
    await userEvent.click(await screen.findByRole("button", { name: "New draft" }));
    const editor = within(await screen.findByTestId("draft-editor"));
    await userEvent.click(editor.getByRole("button", { name: "Save" }));
    expect(await editor.findByText("Give it a title.")).toBeInTheDocument();
    expect(sent).toEqual([]);
    await userEvent.type(editor.getByRole("textbox", { name: /Title/ }), "Dim the hall");
    await userEvent.type(editor.getByRole("textbox", { name: /What it holds/ }), "- Verify: it dims.");
    await userEvent.click(editor.getByRole("button", { name: "Save" }));
    await waitFor(() => { expect(sent).toEqual([{ url: "/api/projects/p1/drafts", body: { title: "Dim the hall", kind: "draft", body: "- Verify: it dims.", priority: "", tags: [], after: [] } }]); });
    await waitFor(() => { expect(screen.queryByTestId("draft-editor")).toBeNull(); });
  });

  it("saves a draft that carries a tag its catalog no longer has, and leaves the tag as it is", async () => {
    const calls = sent;
    stubFetch(({ url, method, body }) => {
      if (method === "POST") {
        calls.push({ url, body });
        return Response.json({ draft: LAMP });
      }
      if (url.endsWith("/labels")) return Response.json(LABELS);
      return Response.json({ ...WAITING, drafts: [{ ...LAMP, tags: ["bug", "retired"] }] });
    });
    show();
    await userEvent.click((await card(LAMP)).getByRole("button", { name: "More actions: Fix the lamp" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Edit" }));
    const editor = within(await screen.findByTestId("draft-editor"));
    await userEvent.type(editor.getByRole("textbox", { name: /Title/ }), " now");
    await userEvent.click(editor.getByRole("button", { name: "Save" }));
    await waitFor(() => { expect(calls).toHaveLength(1); });
    expect(calls[0]).toMatchObject({ url: "/api/projects/p1/drafts/la1p", body: { title: "Fix the lamp now" } });
    expect(calls[0]?.body).not.toHaveProperty("tags");
  });

  it("puts the chosen drafts into a new plan, after naming what is still an idea", async () => {
    show();
    await userEvent.click((await card(LAMP)).getByRole("checkbox"));
    await userEvent.click((await card(GLOW)).getByRole("checkbox"));
    await userEvent.click(within(screen.getByTestId("picked")).getByRole("button", { name: "Add to a plan" }));
    const dialog = within(await screen.findByTestId("to-plan"));
    expect(dialog.getByText(/1 of these is still an idea/)).toBeInTheDocument();
    await userEvent.type(await dialog.findByRole("textbox", { name: "Plan" }), "Lights");
    await userEvent.click(dialog.getByRole("button", { name: "Add" }));
    await waitFor(() => { expect(sent).toEqual([{ url: "/api/projects/p1/drafts-to-plan", body: { drafts: ["la1p", "gl2w"], plan: "Lights" } }]); });
    await waitFor(() => { expect(screen.queryByTestId("picked")).toBeNull(); });
    expect(await screen.findByRole("status")).toHaveTextContent("2 drafts added to a plan");
  });

  it("saves only what was changed, so what another tab changed meanwhile stays", async () => {
    show();
    await userEvent.click((await card(LAMP)).getByRole("button", { name: "More actions: Fix the lamp" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Edit" }));
    const editor = within(await screen.findByTestId("draft-editor"));
    await userEvent.type(editor.getByRole("textbox", { name: /Title/ }), " now");
    await userEvent.click(editor.getByRole("button", { name: "Save" }));
    await waitFor(() => { expect(sent).toEqual([{ url: "/api/projects/p1/drafts/la1p", body: { title: "Fix the lamp now" } }]); });
  });

  it("keeps the other drafts ticked when one is dropped by itself", async () => {
    show();
    await userEvent.click((await card(GLOW)).getByRole("checkbox"));
    await userEvent.click((await card(LAMP)).getByRole("button", { name: "More actions: Fix the lamp" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Drop" }));
    await userEvent.click(within(await screen.findByRole("dialog")).getByRole("button", { name: "Drop" }));
    await waitFor(() => { expect(screen.queryByRole("dialog")).toBeNull(); });
    expect((await card(GLOW)).getByRole("checkbox")).toBeChecked();
  });

  it("drops a draft with a reason, and says why when it could not", async () => {
    show();
    refusal = "the lock is busy";
    await userEvent.click((await card(LAMP)).getByRole("button", { name: "More actions: Fix the lamp" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Drop" }));
    const dialog = within(await screen.findByRole("dialog"));
    await userEvent.type(dialog.getByRole("textbox"), "Sold the lamp");
    await userEvent.click(dialog.getByRole("button", { name: "Drop" }));
    expect(await dialog.findByRole("alert")).toHaveTextContent("the lock is busy");
    refusal = null;
    await userEvent.click(dialog.getByRole("button", { name: "Drop" }));
    await waitFor(() => { expect(screen.queryByRole("dialog")).toBeNull(); });
    expect(sent.at(-1)).toEqual({ url: "/api/projects/p1/drafts/la1p/move", body: { move: "drop", reason: "Sold the lamp" } });
    // What was dropped is one click away, to put it back.
    await userEvent.click(within(await screen.findByRole("status")).getByRole("button", { name: "See what was dropped" }));
    await userEvent.click(screen.getByRole("button", { name: "Filter" }));
    expect(await screen.findByRole("radio", { name: "Dropped" })).toBeChecked();
  });

  it("closes a draft on the archived shift it came from, and offers that for no other draft", async () => {
    const left: Draft = { ...LAMP, id: "le4f", title: "Oil the hinge", archivedShift: "2026-12-10-night" };
    let drafts = [LAMP, left];
    stubFetch(({ url, method, body }) => {
      if (method === "POST") {
        sent.push({ url, body });
        drafts = [LAMP];
        return Response.json({ draft: null });
      }
      return Response.json(url.endsWith("/labels") ? LABELS : { ...WAITING, drafts });
    });
    show();
    await userEvent.click((await card(LAMP)).getByRole("button", { name: "More actions: Fix the lamp" }));
    expect(await screen.findByRole("menuitem", { name: "Drop" })).toBeInTheDocument();
    expect(screen.queryByRole("menuitem", { name: "Not needed" })).toBeNull();
    await userEvent.keyboard("{Escape}");
    await userEvent.click((await card(left)).getByRole("button", { name: "More actions: Oil the hinge" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Not needed" }));
    await userEvent.click(within(await screen.findByRole("dialog")).getByRole("button", { name: "Not needed" }));
    expect(await screen.findByRole("link", { name: "Open the shift" })).toHaveAttribute("href", "/projects/p1/shifts/2026-12-10-night");
    expect(sent).toEqual([{ url: "/api/projects/p1/drafts/le4f/move", body: { move: "not-needed" } }]);
    await waitFor(() => { expect(screen.queryByText("Oil the hinge")).toBeNull(); });
  });

  it("offers what a draft can wait for without the ones that wait for it, and keeps one that is gone", async () => {
    stubFetch(({ url }) => {
      if (url.endsWith("/labels")) return Response.json(LABELS);
      return Response.json({ ...WAITING, drafts: [{ ...LAMP, after: ["gon3"] }, GLOW, { ...LAMP, id: "ha1l", title: "Dim the hall" }] });
    });
    show();
    await userEvent.click((await card(LAMP)).getByRole("button", { name: "More actions: Fix the lamp" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Edit" }));
    const editor = within(await screen.findByTestId("draft-editor"));
    expect(editor.getAllByText("A draft that is gone")).not.toHaveLength(0);
    await userEvent.click(editor.getByRole("combobox", { name: /Waits for/ }));
    expect(await screen.findByRole("option", { name: "Dim the hall" })).toBeInTheDocument();
    expect(screen.queryByRole("option", { name: GLOW.title })).toBeNull();
  });

  it("brings issues in, keeps what was named while they are looked at, and says how many were added", async () => {
    const issue = { url: "https://github.com/o/r/issues/7", repository: "o/r", number: 7, title: "Lamp flickers", body: "It does.", labels: [], open: true, already: null };
    stubFetch(({ url, method, body }) => {
      if (url.endsWith("/labels")) return Response.json(LABELS);
      if (url.endsWith("/bring-in")) {
        sent.push({ url, body });
        return Response.json({ titles: [issue.title] });
      }
      if (url.endsWith("/github-issues")) return Response.json(method === "GET" ? { repository: null, issues: [] } : { issues: [{ said: "o/r#7", issue }, { said: issue.url, issue }] });
      return Response.json(WAITING);
    });
    show();
    await userEvent.click(await screen.findByRole("button", { name: "Import GitHub issues" }));
    const chosen = await screen.findByRole("textbox", { name: "Name issues" });
    await userEvent.type(chosen, `o/r#7 ${issue.url}{Enter}`);
    expect(await screen.findAllByTestId("read-issue")).toHaveLength(1);
    await userEvent.click(screen.getByRole("button", { name: "Back" }));
    expect(await screen.findByRole("textbox", { name: "Name issues" })).toHaveValue(`o/r#7 ${issue.url}`);
    await userEvent.click(screen.getByRole("button", { name: "Show the chosen ones (2)" }));
    await userEvent.click(await screen.findByRole("button", { name: "Add as drafts (1)" }));
    expect(await screen.findByText(/Added from GitHub as drafts: 1/)).toBeInTheDocument();
    expect(sent).toEqual([{ url: "/api/projects/p1/github-issues/bring-in", body: { issues: [issue.url] } }]);
  });

  it("tells issues apart by the comma of the keyboard they are typed on", async () => {
    show();
    await userEvent.click(await screen.findByRole("button", { name: "Import GitHub issues" }));
    await userEvent.type(await screen.findByRole("textbox", { name: "Name issues" }), "7, 8، 9，10、11");
    expect(screen.getByRole("button", { name: "Show the chosen ones (5)" })).toBeEnabled();
  });

  it("leads from a draft a plan took to that plan's page", async () => {
    show(`/projects/p1?tab=drafts&highlight=draft:${DONE.id}`);
    expect(within(await screen.findByTestId("draft-view")).getByRole("link", { name: "Spring" })).toHaveAttribute("href", "/projects/p1/plans/spring");
  });

  it("keeps the filter the person chose when an agent opens a draft of another state", async () => {
    const catalog = new ActionCatalog();
    const router = show(undefined, catalog);
    await card(LAMP);
    await userEvent.click(screen.getByRole("button", { name: "Filter" }));
    await userEvent.click(await screen.findByRole("combobox", { name: "Tags" }));
    await userEvent.click(await screen.findByRole("option", { name: "Bug" }));
    await waitFor(() => { expect(router.state.location.search).toContain("tags=bug"); });
    await act(async () => { await catalog.execute(clickCall("draft.open", { draftId: DONE.id })); });
    expect(new URLSearchParams(router.state.location.search).get("tags")).toBe("bug");
    expect(await screen.findByTestId("draft-view")).toHaveTextContent("Spring");
  });

  it("hands an agent the draft as it reads after it was changed on the open page", async () => {
    const catalog = new ActionCatalog();
    show(undefined, catalog);
    await card(LAMP);
    const changed = { ...LAMP, title: "Fix both lamps", body: "- Verify: both light." };
    stubFetch(({ url, method }) => {
      if (url.endsWith("/labels")) return Response.json(LABELS);
      return Response.json(method === "POST" ? { draft: changed } : { ...WAITING, drafts: [changed, GLOW, DONE] });
    });
    await act(async () => { await catalog.execute(clickCall("draft.save", { projectId: "p1", draftId: LAMP.id, title: changed.title, body: changed.body })); });
    await screen.findByText(changed.title);
    const receipt = await act(() => catalog.execute(clickCall("draft.open", { draftId: LAMP.id })));
    expect(receipt.result).toMatchObject({ title: changed.title, body: changed.body });
  });

  it("names a draft without the marks of its Markdown where only its words are shown", async () => {
    const coded = { ...LAMP, title: "Teach `ns lamp` to dim" };
    stubFetch(({ url }) => {
      if (url.endsWith("/labels")) return Response.json(LABELS);
      return Response.json(url.endsWith("/drafts") ? { ...WAITING, drafts: [coded, GLOW] } : {});
    });
    show("/projects/p1?tab=drafts&highlight=draft%3Agl2w");
    await userEvent.click(await within(await screen.findByTestId("draft-view")).findByRole("button", { name: "Teach ns lamp to dim" }));
    await userEvent.click(await within(await screen.findByTestId("draft-view")).findByRole("button", { name: "More actions: Teach ns lamp to dim" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Drop" }));
    expect(await screen.findByText("Teach ns lamp to dim", { selector: "p" })).toBeInTheDocument();
  });

  it("opens the draft a link names, over the list that holds it", async () => {
    const router = show("/projects/p1?tab=drafts&highlight=draft%3Ado3n");
    expect(await screen.findByTestId("draft-view")).toHaveTextContent("Spring");
    expect(router.state.location.search).toBe("?tab=drafts&state=planned");
  });

  it("says in the open draft why its priority could not change", async () => {
    refusal = "the lock is busy";
    show("/projects/p1?tab=drafts&highlight=draft%3Ala1p");
    const view = within(await screen.findByTestId("draft-view"));
    await userEvent.click(view.getByRole("button", { name: "Priority: High. Change it" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Critical" }));
    expect(await view.findByRole("alert")).toHaveTextContent("the lock is busy");
  });

  it("closes the open draft once it is dropped, so the page says where it went", async () => {
    show("/projects/p1?tab=drafts&highlight=draft%3Ala1p");
    await userEvent.click(within(await screen.findByTestId("draft-view")).getByRole("button", { name: "More actions: Fix the lamp" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Drop" }));
    await userEvent.click(within(await screen.findByRole("dialog", { name: /Drop/ })).getByRole("button", { name: "Drop" }));
    await waitFor(() => { expect(screen.queryByRole("dialog")).toBeNull(); });
    expect(screen.getByRole("status")).toBeInTheDocument();
  });
});
