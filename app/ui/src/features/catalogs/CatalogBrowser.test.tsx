import { ERROR_CODES } from "@contracts/api";
import type { Catalog, CatalogEntry, CatalogGroup, CatalogsResponse } from "@contracts/catalogs";
import { CATALOG_REFUSALS, CATALOG_SCOPES, CATALOG_SOURCES } from "@contracts/catalogs";
import { CHAT_PATHS } from "@contracts/chat";
import { ActionCatalog } from "@shared/catalog/catalog";
import { SETTINGS_PATH } from "@shared/more-pages";
import { act, cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { createMemoryRouter, RouterProvider, useLocation } from "react-router";
import { afterEach, describe, expect, it, vi } from "vitest";
import { agentOf, overviewOf } from "../../../test/agents";
import { stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { CatalogsPage } from "./CatalogsPage";
import { ProjectCatalogs } from "./ProjectCatalogs";
import { openSearch } from "../../../test/open-search";

const PROJECT = "p1";

const entry = (key: string, over: Partial<CatalogEntry> = {}): CatalogEntry => ({
  key,
  title: key,
  description: "",
  when: "",
  facts: [],
  source: CATALOG_SOURCES.shipped,
  sourceLabel: null,
  forAll: true,
  replaced: [],
  hiddenFor: [],
  location: `/plugin/${key}.md`,
  ...over,
});

const group = (key: string, title: string, heldBy: CatalogGroup["heldBy"] = [CATALOG_SOURCES.shipped]): CatalogGroup => ({ key, title, description: "", source: heldBy[0] ?? CATALOG_SOURCES.shipped, heldBy, hiddenFor: [] });

const GATES: Catalog = {
  name: "gates",
  factNames: ["match"],
  ordered: false,
  ready: false,
  groups: [group("languages", "Languages"), group("house", "House rules", [CATALOG_SOURCES.team])],
  entries: [
    entry("none", { title: "No gates", description: "for a project with nothing to run" }),
    entry("languages/go", { title: "Go", description: "a go.mod at the top level", when: "When the project builds with Go.", facts: [{ name: "match", value: "stack" }] }),
    entry("languages/php", { title: "PHP", description: "a composer.json" }),
    entry("house/lint", { title: "House lint", description: "the team's linter", source: CATALOG_SOURCES.team, forAll: false, location: ".nightshift/catalogs/gates/house/lint.md" }),
    entry("house/quick", { title: "Quick", description: "my own fast check", source: CATALOG_SOURCES.person, location: "/home/me/.config/nightshift/catalogs/gates/house/quick.md" }),
  ],
  problems: [{ key: "house/broken", source: CATALOG_SOURCES.team, location: ".nightshift/catalogs/gates/house/broken.md", line: 5, text: "invalid match: it is stack, plugin or fallback" }],
};

const SHIFTS: Catalog = { name: "shifts", factNames: ["ending"], ordered: false, ready: true, groups: [], entries: [entry("tidy", { title: "Tidy", facts: [{ name: "ending", value: "finite" }] })], problems: [] };
const ALL: CatalogsResponse = { catalogs: [SHIFTS, { ...SHIFTS, name: "evidence", ready: false, entries: [] }, GATES, { ...SHIFTS, name: "edge-cases", ready: false, entries: [] }] };

const TEXT = "# House lint — the team's linter\n\n## Detect\n\nA lint config at the top level.\n\nMatch: stack\n";

const SHIFT_TEXT = "# Tidy — finite — clear the bench\n\n## When to use\n\nAfter a release.\n\n## For the agent\n\nNever pick it for a notes folder.\n";

const SCREENS = entry("screens", { title: "Screens", source: CATALOG_SOURCES.person, facts: [{ name: "files", value: "*.png" }, { name: "min", value: "1" }, { name: "type", value: "image" }] });
const WITH_EVIDENCE: CatalogsResponse = { catalogs: [{ ...SHIFTS, name: "evidence", factNames: ["files", "min", "type"], ready: false, entries: [SCREENS] }] };

const waitingPlan = (key: string, name: string) => ({ key, path: null, name, contract: "", gates: [], items: [], record: null });

/** Answers the page's reads and records each change it sends; `refuse` answers a change instead of accepting it. */
const serve = (refuse?: (body: unknown) => Response | null, all: CatalogsResponse = ALL, projects: readonly string[] = [PROJECT]) => {
  const sent: unknown[] = [];
  const read: string[] = [];
  stubFetch(({ url, method, body }) => {
    if (method === "POST" && url.endsWith("/changes")) {
      sent.push(body);
      return refuse?.(body) ?? Response.json({ said: "wrote it" });
    }
    if (url.endsWith("/catalogs")) return Response.json(all);
    if (url.endsWith("/api/projects")) return Response.json({ listPath: "/list", projects: projects.map((id) => ({ id, name: id === PROJECT ? "harbor" : id, path: `/work/${id}`, state: "ready" })) });
    if (url.endsWith("/folders")) return Response.json({ setting: "catalogs.gates.paths", from: "/work/harbor", folders: [], template: { setting: "catalogs.gates.template", file: null, found: true } });
    if (url.includes("/entry?")) {
      const key = new URL(url, "http://app").searchParams.get("key") ?? "";
      read.push(key);
      const found = all.catalogs.flatMap((each) => each.entries).find((candidate) => candidate.key === key);
      if (key === "house/broken") {
        return Response.json({ catalog: "gates", entry: entry(key, { source: CATALOG_SOURCES.team, title: "Broken" }), text: "# Broken\n\nMatch: sometimes\n", problems: GATES.problems });
      }
      if (found === undefined) return new Response(JSON.stringify({ error: ERROR_CODES.notFound }), { status: 404 });
      return Response.json({ catalog: "gates", entry: found, text: key === "tidy" ? SHIFT_TEXT : TEXT.replace("House lint", found.title), problems: [] });
    }
    if (url.endsWith("/plans")) return Response.json({ plans: [waitingPlan(`of-${url.includes(PROJECT) ? PROJECT : "other"}`, url.includes(PROJECT) ? "Spring clean" : "Paint")] });
    if (url.endsWith("/api/agents")) return Response.json(overviewOf(["claude"]));
    if (url.endsWith("/api/agents/claude")) return Response.json(agentOf("claude"));
    if (url.startsWith(CHAT_PATHS.sessions)) {
      if (method === "POST") sent.push(body);
      return Response.json(method === "POST" ? { id: "s1" } : { hosts: ["claude"], sessions: [] });
    }
    return new Response(null, { status: 404 });
  });
  return { sent, read };
};

/** The gates as one project reads them, its own entries among them. */
const showOfProject = (shows = "everything") => show(undefined, `/projects/${PROJECT}?catalog=gates&shows=${shows}`);

/** Stands for the settings page: says which address the app went to. */
const WentToSettings = () => <p data-testid="went-to">{useLocation().search}</p>;

const showAt = (at: string, catalog = new ActionCatalog()) => {
  const router = createMemoryRouter([{ path: "/", element: <CatalogsPage /> }, { path: "/projects/p1", element: <ProjectCatalogs projectId={PROJECT} /> }, { path: SETTINGS_PATH, element: <WentToSettings /> }], { initialEntries: [at] });
  renderWithProviders(<RouterProvider router={router} />, { catalog });
};

const show = async (catalog = new ActionCatalog(), at = "/?catalog=gates") => {
  showAt(at, catalog);
  await screen.findByTestId("catalog-tree");
  return catalog;
};

const cards = () => screen.queryAllByTestId("catalog-card").map((card) => card.getAttribute("data-key"));
const openFolder = (key: string) => {
  const folder = screen.getAllByTestId("catalog-folder").find((block) => block.getAttribute("data-key") === key);
  if (folder === undefined) throw new Error(`no folder ${key}`);
  fireEvent.click(within(folder).getAllByTestId("folder-toggle")[0] ?? folder);
};
const openEntry = async (title: string) => {
  fireEvent.click(await screen.findByRole("button", { name: `Open ${title}` }));
  return within(await screen.findByTestId("catalog-entry"));
};

/** Opens the menu of an open entry and finds one of its choices. */
const chooses = async (view: Pick<typeof screen, "getByRole">, title: string, choice: string) => {
  if (screen.queryByRole("menuitem", { name: choice }) === null) fireEvent.click(view.getByRole("button", { name: `More for ${title}` }));
  return screen.findByRole("menuitem", { name: choice });
};

describe("the catalogs page", () => {
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  it("shows a catalog as open folders of cards that say what an entry is for, from its three sources", async () => {
    serve();
    await show();
    expect(screen.getByTestId("catalog-tree")).toHaveAttribute("data-catalog", "gates");
    expect(screen.getAllByTestId("catalog-folder").map((folder) => folder.getAttribute("data-key"))).toEqual(["languages", "house"]);
    const go = within(screen.getAllByTestId("catalog-card").find((card) => card.getAttribute("data-key") === "languages/go") ?? document.body);
    expect(go.getByText("a go.mod at the top level")).toBeInTheDocument();
    expect(go.getByText("When the project builds with Go.")).toBeInTheDocument();
    expect(go.getByText("A stack, found by its files")).toBeInTheDocument();
    const sources = screen.getAllByTestId("entry-source").map((badge) => badge.getAttribute("data-source"));
    // A card names where it comes from only when Nightshift does not ship it.
    expect(new Set(sources)).toEqual(new Set([CATALOG_SOURCES.team, CATALOG_SOURCES.person]));
    // A folder folds away by its heading, and opens again.
    openFolder("languages");
    expect(cards()).not.toContain("languages/go");
    openFolder("languages");
    expect(cards()).toContain("languages/go");
  });

  it("lists every kind in the rail, shows the one picked, and searches across all of them", async () => {
    serve();
    await show();
    expect(screen.getAllByTestId("catalog-kind").map((kind) => kind.getAttribute("data-catalog"))).toEqual(["shifts", "evidence", "gates", "edge-cases"]);
    fireEvent.click(screen.getAllByTestId("catalog-kind")[0] ?? document.body);
    await waitFor(() => { expect(screen.getByTestId("catalog-tree")).toHaveAttribute("data-catalog", "shifts"); });
    expect(cards()).toEqual(["tidy"]);
    // A search reaches every kind at once, each kind's matches under its own name.
    fireEvent.change(await openSearch("Search every catalog"), { target: { value: "i" } });
    await waitFor(() => { expect(screen.getAllByTestId("catalog-search-kind").map((kind) => kind.getAttribute("data-catalog"))).toEqual(["shifts", "gates"]); });
  });

  it("shows priorities in the order a person gave them, and moves one a place at a time", async () => {
    const priorities: Catalog = { name: "priorities", factNames: ["color"], ordered: true, ready: false, groups: [], problems: [], entries: [entry("urgent", { title: "Urgent" }), entry("low", { title: "Low" }), entry("later", { title: "Later" })] };
    const { sent } = serve(undefined, { catalogs: [GATES, priorities] });
    await show();
    fireEvent.click(screen.getAllByTestId("catalog-kind")[1] ?? document.body);
    // Not by name: that would put Later first.
    await waitFor(() => { expect(cards()).toEqual(["urgent", "low", "later"]); });
    expect(screen.getByRole("button", { name: "Move Urgent earlier" })).toBeDisabled();
    fireEvent.click(screen.getByRole("button", { name: "Move Later earlier" }));
    await waitFor(() => { expect(sent).toEqual([expect.objectContaining({ action: "order", keys: ["urgent", "later", "low"] })]); });
  });

  it("moves a priority past the one shown next to it, over any that are hidden between them", async () => {
    const priorities: Catalog = { name: "priorities", factNames: ["color"], ordered: true, ready: false, groups: [], problems: [], entries: [entry("urgent", { title: "Urgent" }), entry("low", { title: "Low", hiddenFor: [CATALOG_SCOPES.person] }), entry("later", { title: "Later" })] };
    const { sent } = serve(undefined, { catalogs: [GATES, priorities] });
    await show();
    fireEvent.click(screen.getAllByTestId("catalog-kind")[1] ?? document.body);
    await waitFor(() => { expect(cards()).toEqual(["urgent", "later"]); });
    fireEvent.click(screen.getByRole("button", { name: "Move Later earlier" }));
    await waitFor(() => { expect(sent).toEqual([expect.objectContaining({ action: "order", keys: ["later", "urgent", "low"] })]); });
  });

  it("searches every level and filters by source", async () => {
    serve();
    await show();
    fireEvent.change(await openSearch("Search every catalog"), { target: { value: "linter" } });
    await waitFor(() => { expect(cards()).toEqual(["house/lint"]); });
    fireEvent.change(screen.getByRole("textbox", { name: "Search every catalog" }), { target: { value: "languages" } });
    await waitFor(() => { expect(cards()).toEqual(["languages/go", "languages/php"]); });
    fireEvent.change(screen.getByRole("textbox", { name: "Search every catalog" }), { target: { value: "no such thing" } });
    expect(await screen.findByText("Nothing in this catalog matches.")).toBeInTheDocument();
    fireEvent.change(screen.getByRole("textbox", { name: "Search every catalog" }), { target: { value: "" } });
    fireEvent.click(screen.getByRole("button", { name: "Filter" }));
    fireEvent.click(await screen.findByRole("checkbox", { name: "Yours" }));
    await waitFor(() => { expect(screen.getAllByTestId("catalog-folder").map((folder) => folder.getAttribute("data-key"))).toEqual(["house"]); });
  });

  it("shows every entry once the filters are cleared, the hidden ones among them", async () => {
    serve(undefined, { catalogs: [{ ...GATES, entries: [...GATES.entries, entry("house/old", { title: "Old", source: CATALOG_SOURCES.team, hiddenFor: [CATALOG_SCOPES.team] })] }] });
    await show();
    expect(cards()).not.toContain("house/old");
    fireEvent.click(screen.getByRole("button", { name: "Filter" }));
    fireEvent.click(await screen.findByRole("checkbox", { name: "Yours" }));
    await waitFor(() => { expect(cards()).not.toContain("languages/go"); });
    fireEvent.click(screen.getByRole("button", { name: "Clear" }));
    await waitFor(() => { expect(cards()).toEqual(expect.arrayContaining(["languages/go", "house/old"])); });
  });

  it("shows a broken entry's problem with its line, and opens it to be fixed", async () => {
    serve();
    await show();
    const row = within(screen.getByTestId("catalog-problems"));
    expect(row.getByText("1 entry is broken and is not in the catalog")).toBeInTheDocument();
    expect(row.getByTestId("catalog-problem-row")).toHaveTextContent(".nightshift/catalogs/gates/house/broken.md · Line 5: Its Match line must say stack, plugin or fallback.");
    fireEvent.click(row.getByRole("button", { name: "Open it to fix it" }));
    expect(await screen.findByTestId("entry-problems")).toHaveTextContent("Line 5: Its Match line must say stack, plugin or fallback.");
  });

  it("opens an entry over the catalog, and moves through the catalog with the side arrows and the keys", async () => {
    const { read } = serve();
    await show();
    await openEntry("Go");
    fireEvent.click(screen.getByRole("button", { name: "Full view" }));
    expect(await screen.findByTestId("record-full")).toBeInTheDocument();
    const place = () => Number(screen.getByTestId("record-place").textContent.split(" ")[0]);
    const at = place();
    fireEvent.click(screen.getByRole("button", { name: "Next record" }));
    await waitFor(() => { expect(screen.getByTestId("catalog-entry")).toHaveAttribute("data-key", "languages/php"); });
    expect(place()).toBe(at + 1);
    fireEvent.keyDown(window, { key: "ArrowLeft" });
    await waitFor(() => { expect(screen.getByTestId("catalog-entry")).toHaveAttribute("data-key", "languages/go"); });
    // Only the entries opened are read, never the whole catalog.
    expect([...new Set(read)].sort()).toEqual(["languages/go", "languages/php"]);
  });

  it("edits an entry in place as a form and its text, and saves it through one change", async () => {
    const { sent } = serve();
    await showOfProject();
    const view = await openEntry("House lint");
    fireEvent.click(view.getByRole("button", { name: "Edit" }));
    const form = within(await screen.findByTestId("entry-form"));
    expect(form.getByRole("textbox", { name: "Title" })).toHaveValue("House lint");
    // The text is edited section by section, each under its own heading.
    expect(form.getByRole("textbox", { name: "Heading" })).toHaveValue("Detect");
    expect(form.getByRole("textbox", { name: "Text of Detect" })).toHaveValue("\nA lint config at the top level.\n\nMatch: stack\n");
    // The project's own entry is saved where it is: nothing asks who it is for.
    expect(form.queryByTestId("keep-for")).toBeNull();
    fireEvent.change(form.getByRole("textbox", { name: "Title" }), { target: { value: "Lint" } });
    fireEvent.change(form.getByRole("textbox", { name: "Text of Detect" }), { target: { value: "\nMatch: stack\n" } });
    fireEvent.click(form.getByRole("button", { name: "Save" }));
    await waitFor(() => { expect(sent).toHaveLength(1); });
    expect(sent[0]).toEqual({ action: "save", scope: CATALOG_SCOPES.team, key: "house/lint", title: "Lint", description: "the team's linter", facts: {}, text: "# House lint — the team's linter\n\n## Detect\n\nMatch: stack\n" });
    await waitFor(() => { expect(screen.queryByTestId("entry-form")).toBeNull(); });
  });

  it("says that an entry changed in another window while it was written, and saves over it only when the person keeps theirs", async () => {
    let title = "House lint";
    const all = (): CatalogsResponse => ({ catalogs: ALL.catalogs.map((each) => ({ ...each, entries: each.entries.map((one) => (one.key === "house/lint" ? { ...one, title } : one)) })) });
    const sent: unknown[] = [];
    stubFetch(({ url, method, body }) => {
      if (method === "POST") {
        sent.push(body);
        return Response.json({ said: "wrote it" });
      }
      if (url === "/api/projects") return Response.json({ listPath: "/list", projects: [{ id: PROJECT, name: "harbor", path: "/work/harbor", state: "ready" }] });
      if (url.endsWith("/catalogs")) return Response.json(all());
      if (url.includes("/entry?")) return Response.json({ catalog: "gates", entry: all().catalogs.flatMap((each) => each.entries).find((one) => one.key === "house/lint"), text: TEXT.replace("House lint", title), problems: [] });
      return new Response(null, { status: 404 });
    });
    await showOfProject();
    fireEvent.click((await openEntry("House lint")).getByRole("button", { name: "Edit" }));
    const form = within(await screen.findByTestId("entry-form"));
    const text = form.getByRole("textbox", { name: "Text of Detect" });
    fireEvent.change(text, { target: { value: "\nMine.\n" } });
    title = "Lint of all";
    fireEvent.click(form.getByRole("button", { name: "Save" }));
    expect(within(await form.findByTestId("changed-since")).getByText(/Lint of all/)).toBeInTheDocument();
    expect(sent).toEqual([]);
    expect(text).toHaveValue("\nMine.\n");
    expect(form.getByRole("button", { name: "Save" })).toBeDisabled();
    fireEvent.click(form.getByRole("button", { name: "Keep mine" }));
    fireEvent.click(form.getByRole("button", { name: "Save" }));
    await waitFor(() => { expect(sent).toEqual([expect.objectContaining({ key: "house/lint", title: "Lint of all", text: expect.stringContaining("Mine.") as unknown })]); });
  });

  it("puts a ready shift into a plan picked from its project's, says which took it, and offers another project's own plans", async () => {
    const { sent } = serve(undefined, ALL, [PROJECT, "yard"]);
    showAt("/?catalog=shifts");
    const view = await openEntry("Tidy");
    fireEvent.click(view.getByRole("button", { name: "Put into a plan" }));
    const dialog = within(await screen.findByRole("dialog", { name: "Put Tidy into a plan" }));
    fireEvent.click(await dialog.findByRole("combobox", { name: "Plan" }));
    fireEvent.click(await screen.findByRole("option", { name: "Spring clean" }));
    // Another project has plans of its own, so the plan picked in the first is let go.
    fireEvent.click(dialog.getByRole("combobox", { name: "Project" }));
    fireEvent.click(await screen.findByRole("option", { name: "yard" }));
    fireEvent.click(await dialog.findByRole("combobox", { name: "Plan" }));
    expect(await screen.findByRole("option", { name: "Paint" })).toBeInTheDocument();
    expect(dialog.getByRole("button", { name: "Put into the plan" })).toBeDisabled();
    fireEvent.click(screen.getByRole("option", { name: "Paint" }));
    fireEvent.click(dialog.getByRole("button", { name: "Put into the plan" }));
    await waitFor(() => { expect(sent).toEqual([{ action: "use", scope: CATALOG_SCOPES.team, key: "tidy", plan: "Paint" }]); });
    const taken = await view.findByTestId("entry-taken");
    expect(taken).toHaveTextContent("Added to the plan Paint.");
    expect(await within(taken).findByRole("link", { name: "Open the plan" })).toHaveAttribute("href", "/projects/yard/plans/of-other");
  });

  it("says that no project is set up, and where to set one up, when an item has nowhere to go", async () => {
    serve(undefined, ALL, []);
    showAt("/?catalog=shifts");
    fireEvent.click((await openEntry("Tidy")).getByRole("button", { name: "Put into a plan" }));
    const dialog = within(await screen.findByRole("dialog", { name: "Put Tidy into a plan" }));
    expect(await dialog.findByRole("link", { name: "Set one up in Projects" })).toHaveAttribute("href", "/");
    expect(dialog.getByRole("button", { name: "Put into the plan" })).toBeDisabled();
  });

  it("asks for the whole of an evidence entry's check, or for none of it", async () => {
    const { sent } = serve(undefined, WITH_EVIDENCE);
    showAt("/?catalog=evidence");
    fireEvent.click((await openEntry("Screens")).getByRole("button", { name: "Edit" }));
    const form = within(await screen.findByTestId("entry-form"));
    const files = form.getByRole("textbox", { name: "Files it collects" });
    fireEvent.change(files, { target: { value: "" } });
    fireEvent.click(form.getByRole("button", { name: "Save" }));
    expect(await form.findByText(/Fill this in too/)).toBeInTheDocument();
    expect(sent).toEqual([]);
    fireEvent.change(files, { target: { value: "*.jpg" } });
    fireEvent.change(form.getByRole("textbox", { name: "At least" }), { target: { value: "3" } });
    fireEvent.click(form.getByRole("button", { name: "Save" }));
    await waitFor(() => { expect(sent).toEqual([expect.objectContaining({ key: "screens", facts: { files: "*.jpg", min: "3" } })]); });
  });

  it("asks before typed words are lost, and keeps them when the entry fills the screen", async () => {
    serve();
    await show();
    fireEvent.click((await openEntry("House lint")).getByRole("button", { name: "Edit" }));
    fireEvent.change(within(await screen.findByTestId("entry-form")).getByRole("textbox", { name: "Title" }), { target: { value: "Lint it all" } });
    fireEvent.click(screen.getByRole("button", { name: "Full view" }));
    await screen.findByTestId("record-full");
    expect(within(await screen.findByTestId("entry-form")).getByRole("textbox", { name: "Title" })).toHaveValue("Lint it all");
    fireEvent.click(screen.getByRole("button", { name: "Next record" }));
    const asked = within(await screen.findByRole("dialog", { name: "Leave without saving?" }));
    fireEvent.click(asked.getByRole("button", { name: "Cancel" }));
    expect(within(screen.getByTestId("entry-form")).getByRole("textbox", { name: "Title" })).toHaveValue("Lint it all");
    fireEvent.click(screen.getByRole("button", { name: "Next record" }));
    fireEvent.click(within(await screen.findByRole("dialog", { name: "Leave without saving?" })).getByRole("button", { name: "Leave" }));
    await waitFor(() => { expect(screen.getByTestId("catalog-entry")).toHaveAttribute("data-key", "house/quick"); });
    expect(screen.queryByTestId("entry-form")).toBeNull();
  });

  it("asks before an agent that opens another entry loses the words typed in this one", async () => {
    serve();
    const catalog = await show();
    fireEvent.click((await openEntry("House lint")).getByRole("button", { name: "Edit" }));
    const title = () => within(screen.getByTestId("entry-form")).getByRole("textbox", { name: "Title" });
    await screen.findByTestId("entry-form");
    fireEvent.change(title(), { target: { value: "Lint it all" } });
    const opens = (key: string, id: string) => act(() => catalog.execute({ key: "catalogs.open", args: { catalog: "gates", key }, idempotencyKey: id, byPerson: true }));
    // The entry that is open already stays as it is, words and all.
    expect((await opens("house/lint", "o1")).status).toBe("executed");
    expect((await opens("languages/go", "o2")).status).toBe("failed");
    expect(title()).toHaveValue("Lint it all");
    fireEvent.click(within(await screen.findByRole("dialog", { name: "Leave without saving?" })).getByRole("button", { name: "Leave" }));
    await waitFor(() => { expect(screen.getByTestId("catalog-entry")).toHaveAttribute("data-key", "languages/go"); });
  });

  it("names what is wrong with a short name before anything is sent", async () => {
    const { sent } = serve();
    await show();
    fireEvent.click(await chooses(await openEntry("House lint"), "House lint", "Move or rename"));
    const dialog = within(await screen.findByRole("dialog", { name: "Move House lint" }));
    const name = dialog.getByRole("textbox", { name: "Short name" });
    fireEvent.change(name, { target: { value: "House Lint" } });
    expect(name).toHaveAccessibleDescription(/General and readme are taken/);
    expect(dialog.getByRole("button", { name: "Move" })).toBeDisabled();
    fireEvent.click(dialog.getByRole("combobox", { name: "Inside" }));
    fireEvent.click(await screen.findByRole("option", { name: "Languages" }));
    fireEvent.change(name, { target: { value: "lint" } });
    fireEvent.click(dialog.getByRole("button", { name: "Move" }));
    await waitFor(() => { expect(sent).toEqual([{ action: "move", scope: CATALOG_SCOPES.team, key: "house/lint", to: "languages/lint" }]); });
  });

  it("starts a hunt from a ready shift for the project the person names", async () => {
    const { sent } = serve();
    showAt("/?catalog=shifts");
    const view = await openEntry("Tidy");
    fireEvent.click(view.getByRole("button", { name: "Start a hunt from it" }));
    const dialog = within(await screen.findByRole("dialog", { name: "Hunt from Tidy" }));
    await waitFor(() => { expect(dialog.getByRole("combobox", { name: "Project" })).toHaveValue("harbor"); });
    // It waits for the agents to say which of them can run it.
    await waitFor(() => { expect(dialog.getByRole("button", { name: "Start the conversation" })).toBeEnabled(); });
    fireEvent.click(dialog.getByRole("button", { name: "Start the conversation" }));
    await waitFor(() => { expect(sent).toEqual([{ host: "claude", purpose: "plan", projectId: PROJECT }, { text: expect.stringMatching(/Hunt.*`tidy`/) as string }]); });
    expect(await view.findByRole("status")).toBeInTheDocument();
  });

  it("leaves the agent's own lines off a shift's page, and keeps them in its form", async () => {
    serve();
    await show();
    fireEvent.click(screen.getAllByTestId("catalog-kind")[0] ?? document.body);
    const view = await openEntry("Tidy");
    expect(view.getByText("After a release.")).toBeInTheDocument();
    expect(view.queryByText("Never pick it for a notes folder.")).toBeNull();
    fireEvent.click(view.getByRole("button", { name: "Edit" }));
    expect(within(await screen.findByTestId("entry-form")).getByRole("textbox", { name: "Text of For the agent" })).toHaveValue("\nNever pick it for a notes folder.\n");
  });

  it("refuses a broken edit with the problem and its line, and keeps the form open", async () => {
    serve(() =>
      new Response(JSON.stringify({ error: ERROR_CODES.catalogBroken, problems: [{ key: null, source: null, location: null, line: 3, text: "invalid match: it is stack, plugin or fallback" }] }), { status: 400 }),
    );
    await showOfProject();
    const view = await openEntry("House lint");
    fireEvent.click(view.getByRole("button", { name: "Edit" }));
    const form = within(await screen.findByTestId("entry-form"));
    fireEvent.click(form.getByRole("button", { name: "Save" }));
    const refusal = await screen.findByTestId("catalog-refusal");
    expect(refusal).toHaveTextContent("The entry's text does not pass its catalog's check, so it was not saved.");
    expect(within(refusal).getByTestId("catalog-problem")).toHaveTextContent("Line 3: Its Match line must say stack, plugin or fallback.");
    expect(screen.getByTestId("entry-form")).toBeInTheDocument();
  });

  it("saves a shipped entry as a copy in the person's own catalog, the one every project reads", async () => {
    const { sent } = serve();
    await show();
    const view = await openEntry("No gates");
    fireEvent.click(view.getByRole("button", { name: "Edit" }));
    const form = within(await screen.findByTestId("entry-form"));
    // Every project shares this page, so there is nobody to ask about.
    expect(form.queryByRole("radio")).toBeNull();
    fireEvent.click(form.getByRole("button", { name: "Save" }));
    await waitFor(() => { expect(sent).toHaveLength(1); });
    expect(sent[0]).toMatchObject({ action: "save", scope: CATALOG_SCOPES.person, key: "none" });
  });

  it("deletes the team's entry after asking once, and hides a shipped one for the person instead", async () => {
    const { sent } = serve();
    await show();
    const team = await openEntry("House lint");
    fireEvent.click(await chooses(team, "House lint", "Delete"));
    const asked = within(await screen.findByRole("dialog", { name: "Delete House lint?" }));
    expect(sent).toHaveLength(0);
    fireEvent.click(asked.getByRole("button", { name: "Delete" }));
    await waitFor(() => { expect(sent).toEqual([{ action: "delete", scope: CATALOG_SCOPES.team, key: "house/lint" }]); });
    cleanup();

    const again = serve();
    await show();
    const shipped = await openEntry("No gates");
    // One that ships is hidden for the person; Move and Delete are not offered.
    const hide = await chooses(shipped, "No gates", "Hide: All my projects");
    expect(screen.queryByRole("menuitem", { name: "Delete" })).toBeNull();
    expect(screen.queryByRole("menuitem", { name: "Move or rename" })).toBeNull();
    fireEvent.click(hide);
    await waitFor(() => { expect(again.sent).toEqual([{ action: "hide", scope: CATALOG_SCOPES.person, key: "none" }]); });
  });

  it("hides an entry for the person alone and moves the team's entry to another folder", async () => {
    const { sent } = serve();
    await show();
    const view = await openEntry("House lint");
    await chooses(view, "House lint", "Hide: All my projects");
    fireEvent.click(await screen.findByTestId("entry-hide-me"));
    await waitFor(() => { expect(sent).toEqual([{ action: "hide", scope: CATALOG_SCOPES.person, key: "house/lint" }]); });

    fireEvent.click(await chooses(view, "House lint", "Move or rename"));
    const dialog = within(await screen.findByRole("dialog", { name: "Move House lint" }));
    expect(dialog.getByRole("textbox", { name: "Short name" })).toHaveValue("lint");
    fireEvent.change(dialog.getByRole("textbox", { name: "Short name" }), { target: { value: "linter" } });
    fireEvent.click(dialog.getByRole("button", { name: "Move" }));
    await waitFor(() => { expect(sent).toHaveLength(2); });
    expect(sent[1]).toEqual({ action: "move", scope: CATALOG_SCOPES.team, key: "house/lint", to: "house/linter" });
  });

  it("makes an entry from the title a person writes, and opens it ready to be written", async () => {
    const { sent } = serve();
    await show();
    fireEvent.click(screen.getByRole("button", { name: "Add" }));
    fireEvent.click(await screen.findByRole("menuitem", { name: "New entry" }));
    const dialog = within(await screen.findByRole("dialog", { name: "New entry" }));
    fireEvent.change(dialog.getByRole("textbox", { name: "Title" }), { target: { value: "Go" } });
    fireEvent.click(dialog.getByRole("combobox", { name: "Inside" }));
    fireEvent.click(await screen.findByRole("option", { name: "Languages" }));
    fireEvent.click(dialog.getByRole("button", { name: "Make it and write it" }));
    await waitFor(() => { expect(sent).toEqual([{ action: "new", scope: CATALOG_SCOPES.person, key: "languages/go", title: "Go" }]); });
    expect(await screen.findByTestId("entry-form")).toBeInTheDocument();
  });

  it("says in plain words why a change was refused", async () => {
    serve(() => new Response(JSON.stringify({ error: ERROR_CODES.catalogRefused, reason: CATALOG_REFUSALS.taken, detail: "x is already there" }), { status: 409 }));
    await show();
    fireEvent.click(screen.getByRole("button", { name: "Add" }));
    fireEvent.click(await screen.findByRole("menuitem", { name: "New folder" }));
    const dialog = within(await screen.findByRole("dialog", { name: "New folder" }));
    fireEvent.change(dialog.getByRole("textbox", { name: "Title" }), { target: { value: "Languages" } });
    fireEvent.click(dialog.getByRole("button", { name: "Make the folder" }));
    expect(await dialog.findByTestId("catalog-refusal")).toHaveTextContent("Something is already at that place. Choose another name, or open the one that is there.");
  });

  it("gives agents the same reach: list, open, change and delete", async () => {
    const { sent } = serve();
    const catalog = await show();
    const keys = catalog.list().map((action) => action.key).filter((key) => key.startsWith("catalogs."));
    expect(keys.sort()).toEqual(["catalogs.change", "catalogs.delete", "catalogs.list", "catalogs.open"]);
    await catalog.execute({ key: "catalogs.change", args: { catalog: "gates", action: "copy", scope: "me", key: "languages/go" }, idempotencyKey: "t1", byPerson: true });
    expect(sent).toEqual([{ action: "copy", scope: CATALOG_SCOPES.person, key: "languages/go" }]);
    // An item goes into a project's plan, which the page of the catalogs every project reads cannot tell by itself.
    const use = (args: Record<string, unknown>, id: string) => catalog.execute({ key: "catalogs.change", args: { catalog: "shifts", action: "use", scope: "me", key: "tidy", plan: "Spring clean", ...args }, idempotencyKey: id, byPerson: true });
    await use({ projectId: PROJECT, newPlan: true }, "t2");
    expect(sent.at(-1)).toEqual({ action: "use", scope: CATALOG_SCOPES.person, key: "tidy", plan: "Spring clean" });
    expect(sent).toHaveLength(2);
  });

  describe("with profiles, which Settings holds", () => {
    const RECEIPT = entry("house", { title: "House receipt", source: CATALOG_SOURCES.person });
    const WITH_PROFILES: CatalogsResponse = {
      catalogs: [
        GATES,
        { ...SHIFTS, name: "receipts", ready: false, entries: [RECEIPT] },
        { ...SHIFTS, name: "profiles", ready: false, entries: [entry("night-work", { title: "Night work", facts: [{ name: "receipt", value: "house" }] })] },
      ],
    };

    it("lists none of them, and a link to them goes to Settings", async () => {
      serve(undefined, WITH_PROFILES);
      await show();
      expect(screen.getAllByTestId("catalog-kind").map((kind) => kind.getAttribute("data-catalog"))).toEqual(["gates", "receipts"]);
      cleanup();
      showAt("/?catalog=profiles");
      expect(await screen.findByTestId("went-to")).toHaveTextContent("?section=profiles");
    });

    it("finds one by its words, and opens it in Settings for a person and for an agent", async () => {
      serve(undefined, WITH_PROFILES);
      await show();
      fireEvent.change(await openSearch("Search every catalog"), { target: { value: "night" } });
      fireEvent.click(await screen.findByRole("button", { name: "Open Night work" }));
      expect(await screen.findByTestId("went-to")).toHaveTextContent("?section=profiles&profile=night-work");
      cleanup();
      const catalog = await show();
      await catalog.execute({ key: "catalogs.open", args: { catalog: "profiles", key: "night-work" }, idempotencyKey: "t2", byPerson: true });
      expect(await screen.findByTestId("went-to")).toHaveTextContent("?section=profiles&profile=night-work");
    });

    it("says which profiles are left without a template before it is deleted", async () => {
      serve(undefined, WITH_PROFILES);
      await show();
      fireEvent.click(screen.getAllByTestId("catalog-kind")[1] ?? document.body);
      fireEvent.click(await chooses(await openEntry("House receipt"), "House receipt", "Delete"));
      expect(await screen.findByRole("dialog", { name: "Delete House receipt?" })).toHaveTextContent("Night work");
    });
  });
});
