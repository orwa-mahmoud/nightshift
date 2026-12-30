import { CATALOG_SCOPES, CATALOG_SOURCES, type CatalogEntry, type CatalogsResponse } from "@contracts/catalogs";
import { cleanup, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { createMemoryRouter, RouterProvider, useLocation } from "react-router";
import { afterEach, describe, expect, it, vi } from "vitest";
import { stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { CatalogsPage } from "./CatalogsPage";
import { ProjectCatalogs } from "./ProjectCatalogs";

const entry = (key: string, over: Partial<CatalogEntry> = {}): CatalogEntry => ({ key, title: key, description: "", when: "", facts: [], source: CATALOG_SOURCES.shipped, sourceLabel: null, forAll: true, replaced: [], hiddenFor: [], location: `/shared/${key}.md`, ...over });
const OWN = entry("Lint", { source: CATALOG_SOURCES.team, forAll: false, replaced: [CATALOG_SOURCES.shipped] });
const ALONE = entry("Deploy", { source: CATALOG_SOURCES.team, forAll: false });
const HIDDEN = entry("Audit", { hiddenFor: [CATALOG_SCOPES.team] });
const COMMON = entry("Types");
const READ: CatalogsResponse = { catalogs: [{ name: "gates", factNames: [], ordered: false, ready: false, entries: [OWN, ALONE, HIDDEN, COMMON], groups: [], problems: [] }] };

const serve = (all: CatalogsResponse = READ) => {
  const sent: { url: string; body: unknown }[] = [];
  stubFetch(({ url, method, body }) => {
    if (method === "POST") {
      sent.push({ url, body });
      return Response.json({ said: "done" });
    }
    if (url.endsWith("/copies")) return Response.json({ copies: [] });
    if (url.endsWith("/catalogs")) return Response.json(all);
    if (url.endsWith("/folders")) return Response.json({ setting: null, from: "/work", folders: [], template: { setting: null, file: null, found: true } });
    if (url.includes("/entry?")) {
      const key = new URL(url, "http://app").searchParams.get("key");
      return Response.json({ catalog: "gates", entry: all.catalogs[0]?.entries.find((each) => each.key === key), text: `# ${key ?? ""}\n`, problems: [] });
    }
    return new Response(null, { status: 404 });
  });
  renderWithProviders(<RouterProvider router={createMemoryRouter([{ path: "/", element: <ProjectCatalogs projectId="harbor" /> }], { initialEntries: ["/?catalog=gates"] })} />);
  return sent;
};
const titles = () => screen.queryAllByTestId("catalog-card").map((card) => card.getAttribute("data-key"));
const editing = async (title: string) => {
  await userEvent.click(await screen.findByRole("button", { name: `Open ${title}` }));
  await userEvent.click(await screen.findByRole("button", { name: "Edit" }));
  return within(await screen.findByTestId("entry-form"));
};

describe("what a project keeps of the catalogs", () => {
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  it("shows what is as it is for this project alone, and everything on asking", async () => {
    serve();
    await waitFor(() => { expect(titles().toSorted()).toEqual(["Audit", "Deploy", "Lint"]); });
    await userEvent.click(screen.getByRole("radio", { name: "Everything it reads" }));
    await waitFor(() => { expect(titles().toSorted()).toEqual(["Deploy", "Lint", "Types"]); });
  });

  it("leads from a project with nothing of its own to everything it reads", async () => {
    serve({ catalogs: READ.catalogs.map((catalog) => ({ ...catalog, entries: [COMMON] })) });
    const tab = within(await screen.findByTestId("project-catalogs"));
    await userEvent.click(await tab.findByRole("button", { name: "Everything it reads" }));
    await waitFor(() => { expect(titles()).toEqual(["Types"]); });
  });

  it("asks who a change is for, and only the second answer keeps a copy in the project", async () => {
    const sent = serve();
    await userEvent.click(await screen.findByRole("radio", { name: "Everything it reads" }));
    const form = await editing("Types");
    expect(form.getByRole("radio", { name: "All my projects" })).toBeChecked();
    await userEvent.click(form.getByRole("radio", { name: "This project only" }));
    await userEvent.click(form.getByRole("button", { name: "Save" }));
    await waitFor(() => { expect(sent).toHaveLength(1); });
    expect(sent[0]).toMatchObject({ url: "/api/projects/harbor/catalogs/gates/changes", body: { action: "save", scope: CATALOG_SCOPES.team, key: "Types" } });
  });

  it("gives back only an entry the other projects have too", async () => {
    serve();
    await userEvent.click(await screen.findByRole("button", { name: "Open Deploy" }));
    expect(within(await screen.findByTestId("catalog-entry")).queryByRole("button", { name: "Use the shared one again" })).toBeNull();
    cleanup();
    const sent = serve();
    await userEvent.click(await screen.findByRole("button", { name: "Open Lint" }));
    await userEvent.click(await screen.findByRole("button", { name: "Use the shared one again" }));
    expect(sent).toEqual([]);
    await userEvent.click(within(await screen.findByRole("dialog", { name: "Use the shared Lint again?" })).getByRole("button", { name: "Use the shared one again" }));
    await waitFor(() => { expect(sent).toEqual([{ url: "/api/projects/harbor/catalogs/gates/changes", body: { action: "delete", scope: CATALOG_SCOPES.team, key: "Lint" } }]); });
  });

  it("is where a saved link to the catalogs of a project leads", async () => {
    stubFetch(() => Response.json({ catalogs: [], copies: [] }));
    const Went = () => <p data-testid="went-to">{useLocation().pathname + useLocation().search}</p>;
    renderWithProviders(<RouterProvider router={createMemoryRouter([{ path: "/catalogs", element: <CatalogsPage /> }, { path: "*", element: <Went /> }], { initialEntries: ["/catalogs?project=harbor&catalog=gates"] })} />);
    expect(await screen.findByTestId("went-to")).toHaveTextContent("/projects/harbor?tab=catalogs&catalog=gates");
  });
});
