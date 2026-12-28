import { CATALOG_SCOPES, CATALOG_SOURCES, type Catalog, type CatalogEntry, type CatalogEntryDetail, type CatalogSource } from "@contracts/catalogs";
import { cleanup, screen, waitFor, within } from "@testing-library/react";
import { GONE_WITH, wouldLoseWords } from "@shared/ui/held-words";
import userEvent from "@testing-library/user-event";
import { createMemoryRouter, RouterProvider } from "react-router";
import { afterEach, describe, expect, it, vi } from "vitest";
import { stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { CatalogsPage } from "./CatalogsPage";
import { copiesAmong, type ProjectEntry } from "./project-entries";

const KEY = "lint";
const entry = (source: CatalogSource): CatalogEntry => ({ key: KEY, title: "Lint", description: "", when: "", facts: [], source, sourceLabel: null, replaced: [], hiddenFor: [], location: `${source}/${KEY}.md` });
const detail = (text: string, source: CatalogSource): CatalogEntryDetail => ({ catalog: "gates", entry: entry(source), text, problems: [] });
const held = (project: string, text: string): ProjectEntry => ({ project, catalog: "gates", key: KEY, title: "Lint", location: "", forTeam: false, detail: detail(text, CATALOG_SOURCES.team) });
const projectsOf = (copies: ReturnType<typeof copiesAmong>) => copies.map(({ isCommon, entries }) => ({ isCommon, projects: entries.map(({ project }) => project) }));

describe("the copies projects hold", () => {
  it("are the entries that say what every project reads, never one that differs", () => {
    const found = copiesAmong([held("a", "# Lint\n"), held("b", "# Lint, my way\n")], () => detail("# Lint", CATALOG_SOURCES.shipped));
    expect(projectsOf(found)).toEqual([{ isCommon: true, projects: ["a"] }]);
  });

  it("are the same words in several projects, unless the person has words of their own for every project", () => {
    const same = [held("a", "# Mine"), held("b", "# Mine")];
    expect(projectsOf(copiesAmong(same, () => undefined))).toEqual([{ isCommon: false, projects: ["a", "b"] }]);
    expect(projectsOf(copiesAmong(same, () => detail("# Lint", CATALOG_SOURCES.shipped)))).toEqual([{ isCommon: false, projects: ["a", "b"] }]);
    expect(copiesAmong(same, () => detail("# Other", CATALOG_SOURCES.person))).toEqual([]);
  });

  it("are not two sets of different words, since only one could be read by every project", () => {
    expect(copiesAmong([held("a", "1"), held("b", "1"), held("c", "2"), held("d", "2")], () => undefined)).toEqual([]);
  });
});

/** Serves two projects whose own entries say `texts`, with a shipped one for the rest; answers the changes that were sent, with where. */
const serve = (texts: Readonly<Record<string, string>>, shared = false) => {
  const own = new Map(Object.entries(texts));
  const sent: { url: string; body: unknown }[] = [];
  const catalogOf = (source: CatalogSource): Catalog => ({ name: "gates", factNames: [], ordered: false, ready: false, entries: [entry(source)], groups: [], problems: [] });
  stubFetch(({ url, method, body }) => {
    const project = /\/projects\/(\w+)\//u.exec(url)?.[1] ?? "";
    const text = own.get(project);
    const source = text === undefined ? CATALOG_SOURCES.shipped : CATALOG_SOURCES.team;
    if (method === "POST") {
      sent.push({ url, body });
      if (JSON.stringify(body).includes('"delete"')) own.delete(project);
      if (JSON.stringify(body).includes('"scope":"team","key":"lint","title"')) own.set(project, "# Changed");
      return Response.json({ said: "done" });
    }
    if (url === "/api/projects") return Response.json({ listPath: "", projects: ["harbor", "lake"].map((id) => ({ id, name: id, path: `/work/${id}`, state: "ready" })) });
    if (url.endsWith("/catalogs")) return Response.json({ catalogs: [catalogOf(source)] });
    if (url.includes("/entry?")) return Response.json(detail(text ?? "# Lint", source));
    if (url.endsWith("/sharing")) return Response.json({ repository: shared ? "/work" : null, categories: [{ category: "catalogs", choice: "shared", paths: [] }] });
    if (url.endsWith("/folders")) return Response.json({ setting: "catalogs.gates.paths", from: "/work", folders: [], template: { setting: "catalogs.gates.template", file: null, found: true } });
    return new Response(null, { status: 404 });
  });
  const router = createMemoryRouter([{ path: "/", element: <CatalogsPage /> }], { initialEntries: ["/?catalog=gates"] });
  renderWithProviders(<RouterProvider router={router} />);
  return { sent, router };
};

describe("one set of catalogs for every project", () => {
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  it("writes the same words of several projects once for all of them before it takes the copies out", async () => {
    const { sent } = serve({ harbor: "# Mine", lake: "# Mine" });
    await userEvent.click(within(await screen.findByTestId("copies-found")).getByRole("button"));
    expect(await screen.findAllByTestId("project-copy")).toHaveLength(2);
    expect(sent).toEqual([]);
    await userEvent.click(screen.getByRole("button", { name: "Remove 2 copies" }));
    await waitFor(() => { expect(sent).toHaveLength(3); });
    expect(sent[0]).toMatchObject({ url: "/api/catalogs/gates/changes", body: { action: "save", scope: CATALOG_SCOPES.person, key: KEY, text: "# Mine" } });
    expect(sent.slice(1).map(({ url }) => url)).toEqual(["/api/projects/harbor/catalogs/gates/changes", "/api/projects/lake/catalogs/gates/changes"]);
    expect(sent[1]?.body).toEqual({ action: "delete", scope: CATALOG_SCOPES.team, key: KEY });
  });

  it("does not choose a copy a team gets through Git", async () => {
    serve({ harbor: "# Lint" }, true);
    await userEvent.click(within(await screen.findByTestId("copies-found")).getByRole("button"));
    expect(await screen.findByRole("checkbox", { name: "harbor" })).not.toBeChecked();
    expect(screen.getByRole("button", { name: /^Remove/u })).toBeDisabled();
  });

  it("saves a change for one project into that project, and then shows it there", async () => {
    const { sent, router } = serve({});
    await userEvent.click(await screen.findByRole("button", { name: "Open Lint" }));
    await userEvent.click(await screen.findByRole("button", { name: "Edit" }));
    const form = within(await screen.findByTestId("entry-form"));
    await userEvent.type(form.getByRole("textbox", { name: "Title" }), " of harbor");
    await userEvent.click(form.getByRole("radio", { name: "One project only" }));
    await waitFor(() => { expect(form.getByRole("button", { name: "Save" })).toBeEnabled(); });
    // A move while the form holds words would ask the person to lose what was just saved.
    const asksOnMove: boolean[] = [];
    router.subscribe(() => { asksOnMove.push(wouldLoseWords(GONE_WITH.part)); });
    await userEvent.click(form.getByRole("button", { name: "Save" }));
    await waitFor(() => { expect(sent).toHaveLength(1); });
    expect(sent[0]).toMatchObject({ url: "/api/projects/harbor/catalogs/gates/changes", body: { action: "save", scope: CATALOG_SCOPES.team, key: KEY } });
    await waitFor(() => { expect(router.state.location.search).toContain("project=harbor"); });
    expect(asksOnMove).not.toContain(true);
  });

  it("does not write over the version a project already has", async () => {
    const { sent } = serve({ harbor: "# Harbor's" });
    await userEvent.click(await screen.findByRole("button", { name: "Open Lint" }));
    await userEvent.click(await screen.findByRole("button", { name: "Edit" }));
    const form = within(await screen.findByTestId("entry-form"));
    await userEvent.click(form.getByRole("radio", { name: "One project only" }));
    expect(await form.findByRole("status")).toBeInTheDocument();
    expect(form.getByRole("button", { name: "Save" })).toBeDisabled();
    expect(sent).toEqual([]);
  });
});
