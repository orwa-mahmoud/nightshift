import { API_PATHS } from "@contracts/api";
import type { OpenFinding } from "@contracts/findings";
import { type MigrateRequest, PROJECT_PATHS } from "@contracts/projects";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { createMemoryRouter, RouterProvider } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { stubFetch } from "../../../test/fetch-stub";
import { openSearch } from "../../../test/open-search";
import { renderWithProviders } from "../../../test/render";
import { FindingActions } from "./FindingActions";
import { FindingsPanel } from "./FindingsPanel";

const LAMP: OpenFinding = { id: "25e6eff9", title: "The lamp flickers", evidence: "seen twice in the hall", day: "2026-12-10", shift: "night", shiftId: "r1", item: { id: "bb22", title: "2. Fix the lamp." }, path: ".nightshift/shifts/night/inbox/snags/the-lamp-flickers-nqca.md" };
const DOOR: OpenFinding = { ...LAMP, id: "0aa1bb2c", title: "A door sticks", evidence: "", day: "", shift: "", shiftId: null, item: null, path: ".nightshift/inbox/snags/a-door-sticks-j2jz.md" };

const PROJECTS = { listPath: "", projects: [{ id: "p1", name: "hall", path: "/work/hall", state: "ready" }] };

let left: readonly OpenFinding[];
let sent: { url: string; body: unknown }[];

const card = async (title: string) => {
  const found = (await screen.findAllByTestId("finding-card")).find((each) => each.textContent.includes(title));
  if (found === undefined) throw new Error(`no card for ${title}`);
  return within(found);
};

describe("a project's open findings", () => {
  beforeEach(() => {
    left = [LAMP, DOOR];
    sent = [];
    stubFetch(({ url, method, body }) => {
      if (method === "POST") {
        sent.push({ url, body });
        left = left.filter((finding) => !url.includes(finding.id));
        return Response.json(url.endsWith("/draft") ? { draftId: "m3yr" } : { findings: left });
      }
      return url === API_PATHS.projects ? Response.json(PROJECTS) : Response.json({ findings: left });
    });
  });

  const show = (path = "/") => {
    renderWithProviders(<RouterProvider router={createMemoryRouter([{ path: "/", element: <><FindingActions /><FindingsPanel projectId="p1" /></> }], { initialEntries: [path] })} />);
  };

  afterEach(() => vi.unstubAllGlobals());

  it("names the shift and the item each was found in, and what was seen", async () => {
    show();
    const lamp = await card(LAMP.title);
    expect(lamp.getByRole("link", { name: "night" })).toHaveAttribute("href", "/projects/p1/shifts/r1");
    expect(lamp.getByText(/2\. Fix the lamp\./)).toBeInTheDocument();
    expect(lamp.getByText("seen twice in the hall")).toBeInTheDocument();
    expect((await card(DOOR.title)).getByText("Carried over from a finished shift")).toBeInTheDocument();
  });

  it("chooses every finding at once, and never one a search hides", async () => {
    show();
    await card(LAMP.title);
    await userEvent.click(screen.getByRole("checkbox", { name: "Choose all 2" }));
    expect(screen.getByTestId("picked")).toHaveTextContent("2 chosen");
    await userEvent.click(screen.getByRole("button", { name: "Clear" }));
    await userEvent.type(await openSearch("Search"), "door");
    await waitFor(() => { expect(screen.getAllByTestId("finding-card")).toHaveLength(1); });
    expect(screen.queryByRole("checkbox", { name: /Choose all/ })).toBeNull();
  });

  it("closes one with what became of it, asking for the reason the log keeps", async () => {
    show();
    await userEvent.click((await card(LAMP.title)).getByRole("button", { name: "Close" }));
    const dialog = within(await screen.findByTestId("close-finding"));
    await userEvent.click(dialog.getByRole("button", { name: "Close it" }));
    expect(await dialog.findByText("Say what fixed it.")).toBeInTheDocument();
    expect(sent).toEqual([]);
    await userEvent.click(dialog.getByRole("radio", { name: "Not a problem" }));
    await userEvent.type(dialog.getByRole("textbox", { name: /Why/ }), "It is a candle.");
    await userEvent.click(dialog.getByRole("button", { name: "Close it" }));
    await waitFor(() => { expect(sent).toEqual([{ url: "/api/projects/p1/findings/25e6eff9/close", body: { as: "rejected-because", note: "It is a candle." } }]); });
    await waitFor(() => { expect(screen.queryByText(LAMP.title)).toBeNull(); });
  });

  it("keeps one for later in one click, and says where it went", async () => {
    show();
    await userEvent.click((await card(DOOR.title)).getByRole("button", { name: "Keep for later" }));
    expect(await screen.findByRole("status")).toHaveTextContent("Kept as a draft");
    expect(screen.getByRole("link", { name: "See the drafts" })).toHaveAttribute("href", "/projects/p1?tab=drafts");
    expect(sent.map(({ url }) => url)).toEqual(["/api/projects/p1/findings/0aa1bb2c/draft"]);
    await waitFor(() => { expect(screen.queryByText(DOOR.title)).toBeNull(); });
  });

  it("closes the ones chosen together, for one reason", async () => {
    show();
    await card(LAMP.title);
    for (const finding of [LAMP, DOOR]) await userEvent.click(screen.getByRole("checkbox", { name: `Choose ${finding.title}` }));
    await userEvent.click(within(screen.getByTestId("picked")).getByRole("button", { name: "Close" }));
    const dialog = within(await screen.findByTestId("close-finding"));
    await userEvent.click(dialog.getByRole("radio", { name: "Fixed" }));
    await userEvent.type(dialog.getByRole("textbox"), "abc1234");
    await userEvent.click(dialog.getByRole("button", { name: "Close all 2" }));
    await waitFor(() => { expect(sent).toEqual(["25e6eff9", "0aa1bb2c"].map((id) => ({ url: `/api/projects/p1/findings/${id}/close`, body: { as: "fixed", note: "abc1234" } }))); });
    expect(await screen.findByText("No loose ends")).toBeInTheDocument();
  });

  it("closes only what is left when a first try stopped halfway", async () => {
    let refuses = true;
    stubFetch(({ url, method, body }) => {
      if (method !== "POST") return url === API_PATHS.projects ? Response.json(PROJECTS) : Response.json({ findings: left });
      if (refuses && url.includes(DOOR.id)) return Response.json({ error: "ns-refused", detail: "the log is busy" }, { status: 409 });
      sent.push({ url, body });
      left = left.filter((finding) => !url.includes(finding.id));
      return Response.json({ findings: left });
    });
    show();
    await card(LAMP.title);
    for (const finding of [LAMP, DOOR]) await userEvent.click(screen.getByRole("checkbox", { name: `Choose ${finding.title}` }));
    await userEvent.click(within(screen.getByTestId("picked")).getByRole("button", { name: "Close" }));
    const dialog = within(await screen.findByTestId("close-finding"));
    await userEvent.type(dialog.getByRole("textbox"), "abc1234");
    await userEvent.click(dialog.getByRole("button", { name: "Close all 2" }));
    expect(await dialog.findByRole("alert")).toBeInTheDocument();
    refuses = false;
    await userEvent.click(dialog.getByRole("button", { name: "Close all 2" }));
    await waitFor(() => { expect(sent.map(({ url }) => url)).toEqual([LAMP.id, DOOR.id].map((id) => `/api/projects/p1/findings/${id}/close`)); });
  });

  it("opens the finding a link names", async () => {
    show("/?highlight=finding%3A25e6eff9");
    expect(await screen.findByTestId("finding-view")).toHaveTextContent("seen twice in the hall");
  });

  it("closes the open finding once it is kept, so the page says where it went", async () => {
    show("/?highlight=finding%3A25e6eff9");
    await userEvent.click(within(await screen.findByTestId("finding-view")).getByRole("button", { name: "Keep for later" }));
    await waitFor(() => { expect(screen.queryByRole("dialog")).toBeNull(); });
    expect(await screen.findByRole("status")).toHaveTextContent("Kept as a draft");
  });

  it("says in the open finding why it could not be kept", async () => {
    stubFetch(({ url, method }) => {
      if (method === "POST") return Response.json({ error: "ns-refused", detail: "The log is locked." }, { status: 409 });
      return url === API_PATHS.projects ? Response.json(PROJECTS) : Response.json({ findings: left });
    });
    show("/?highlight=finding%3A25e6eff9");
    await userEvent.click(within(await screen.findByTestId("finding-view")).getByRole("button", { name: "Keep for later" }));
    expect(await within(screen.getByTestId("finding-view")).findByRole("alert")).toHaveTextContent("The log is locked.");
  });

  it("says that the finding a link names is gone, over the list, until the person closes that", async () => {
    show("/?highlight=finding%3Aclosed1");
    expect(await screen.findByText("lamp flickers", { exact: false })).toBeInTheDocument();
    const said = await screen.findByTestId("named-record-gone");
    await userEvent.click(within(said).getByRole("button", { name: "Close" }));
    await waitFor(() => { expect(screen.queryByTestId("named-record-gone")).toBeNull(); });
  });

  it("gives the findings still in a shared log a file each, and offers it only while there are some", async () => {
    let filed = false;
    stubFetch(({ url, body }) => {
      if (url !== PROJECT_PATHS.migrate) return Response.json({ ...PROJECTS, findings: [{ ...DOOR, path: filed ? DOOR.path : ".nightshift/inbox/snag-log.md" }] });
      const { apply } = body as MigrateRequest;
      filed = apply;
      return Response.json({ done: apply, able: true, atWork: [], moves: 0, lists: 0, contracts: 0, settings: 0, links: 0, decisions: 0, snags: 1, copies: [], said: "  snag  a (new)" });
    });
    show();
    await userEvent.click(within(await screen.findByTestId("findings-in-old-log")).getByRole("button", { name: "Migrate" }));
    const asking = within(await screen.findByRole("dialog"));
    await waitFor(() => { expect(asking.getByRole("button", { name: "Migrate" })).toBeEnabled(); });
    expect(filed).toBe(false);
    await userEvent.click(asking.getByRole("button", { name: "Migrate" }));
    await waitFor(() => { expect(screen.queryByTestId("findings-in-old-log")).toBeNull(); });
    await card(DOOR.title);
  });
});
