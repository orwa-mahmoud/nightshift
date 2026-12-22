import type { Draft, DraftsResponse, LabelsResponse } from "@contracts/drafts";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { createMemoryRouter, RouterProvider } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { DraftActions } from "./DraftActions";
import { DraftsPanel } from "./DraftsPanel";

const LAMP: Draft = { id: "la1p", kind: "draft", state: "open", title: "Fix the lamp", body: "- Verify: it lights.", priority: "high", tags: ["bug"], after: [], from: "", created: "2026-12-16 10:00 (UTC+04:00)", plan: "", closed: "", path: ".nightshift/staging/drafts/fix-the-lamp-la1p.md" };
const GLOW: Draft = { ...LAMP, id: "gl2w", kind: "idea", title: "Make it glow", body: "", priority: null, tags: [], after: ["la1p"], path: ".nightshift/staging/drafts/make-it-glow-gl2w.md" };
const DONE: Draft = { ...LAMP, id: "do3n", state: "planned", title: "Paint the door", plan: "[Spring](../plans/spring.md#ab12)" };
const WAITING: DraftsResponse = { drafts: [LAMP, GLOW, DONE], orders: [{ title: "Bug hunt", body: "- Only the API.", created: "2026-12-10T21:00", hours: "5" }], ordersPath: ".nightshift/staging/work-orders.md" };
const label = (key: string, name: string) => ({ key, name, when: "", color: "red", hidden: false });
const LABELS: LabelsResponse = { priorities: [label("critical", "Critical"), label("high", "High")], tags: [label("bug", "Bug")] };

let sent: { url: string; body: unknown }[];
let refusal: string | null;

const show = (path = "/projects/p1?tab=drafts") => {
  const router = createMemoryRouter([{ path: "/projects/:projectId", element: <><DraftActions /><DraftsPanel projectId="p1" /></> }], { initialEntries: [path] });
  renderWithProviders(<RouterProvider router={router} />);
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
    await userEvent.click(screen.getByRole("radio", { name: "Planned" }));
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

  it("writes a new draft with what the person chose", async () => {
    show();
    await userEvent.click(await screen.findByRole("button", { name: "New draft" }));
    const editor = within(await screen.findByTestId("draft-editor"));
    expect(editor.getByRole("button", { name: "Save" })).toBeDisabled();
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
    await userEvent.type(await dialog.findByRole("combobox", { name: "Plan" }), "Lights");
    expect(dialog.getByText("Starts a new plan: Lights")).toBeInTheDocument();
    await userEvent.click(dialog.getByRole("button", { name: "Add" }));
    await waitFor(() => { expect(sent).toEqual([{ url: "/api/projects/p1/drafts-to-plan", body: { drafts: ["la1p", "gl2w"], plan: "Lights" } }]); });
    await waitFor(() => { expect(screen.queryByTestId("picked")).toBeNull(); });
    expect(await screen.findByRole("status")).toHaveTextContent("2 drafts added to a plan");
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
    expect(screen.getByRole("radio", { name: "Dropped" })).toBeChecked();
  });

  it("leads from a draft a plan took to that plan's page", async () => {
    show(`/projects/p1?tab=drafts&highlight=draft:${DONE.id}`);
    expect(within(await screen.findByTestId("draft-view")).getByRole("link", { name: "Spring" })).toHaveAttribute("href", "/projects/p1/plans/spring");
  });

  it("opens the draft a link names, over the list that holds it", async () => {
    const router = show("/projects/p1?tab=drafts&highlight=draft%3Ado3n");
    expect(await screen.findByTestId("draft-view")).toHaveTextContent("Spring");
    expect(router.state.location.search).toBe("?tab=drafts&state=planned");
  });
});
