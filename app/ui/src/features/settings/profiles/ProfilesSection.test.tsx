import { CATALOG_SCOPES, CATALOG_SOURCES, type Catalog, type CatalogChange, type CatalogEntry, type ProfileUse } from "@contracts/catalogs";
import { profilePath } from "@shared/catalogs/profile-path";
import { SETTINGS_PATH } from "@shared/more-pages";
import { cleanup, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { createMemoryRouter, RouterProvider } from "react-router";
import { afterEach, describe, expect, it, vi } from "vitest";
import { overviewOf } from "../../../../test/agents";
import { stubFetch } from "../../../../test/fetch-stub";
import { renderWithProviders } from "../../../../test/render";
import { ProfilesSection } from "./ProfilesSection";

const PICKS = { planItem: "recommended", planContract: "recommended", receipt: "recommended", morningReport: "recommended" };

const entry = (key: string, title: string, over: Partial<CatalogEntry> = {}): CatalogEntry => ({
  key, title, description: "", when: "", facts: [], source: CATALOG_SOURCES.person, sourceLabel: null, forAll: true, replaced: [], hiddenFor: [], location: `/home/me/${key}.md`, ...over,
});
const profile = (key: string, title: string, picks: Partial<typeof PICKS> = {}, over: Partial<CatalogEntry> = {}): CatalogEntry =>
  entry(key, title, { facts: Object.entries({ ...PICKS, ...picks }).map(([name, value]) => ({ name, value })), ...over });
const catalog = (name: string, entries: readonly CatalogEntry[], over: Partial<Catalog> = {}): Catalog => ({ name, factNames: [], ordered: false, ready: false, groups: [], entries: [...entries], problems: [], ...over });

const SHIPPED = profile("recommended", "Recommended", {}, { source: CATALOG_SOURCES.shipped });
const NIGHT = profile("night-work", "Night work", {}, { description: "for long nights" });
const SHAPE = entry("recommended", "Recommended shape", { source: CATALOG_SOURCES.shipped });
const TEXT = "# Night work — for long nights\n\nReceipt: recommended\n\n## Notes\n\nKeep it calm.\n";

/** Answers the section's reads with these profiles, and records what it sends. */
const serve = (profiles: Partial<Catalog> & { readonly entries: readonly CatalogEntry[] }, projects: readonly ProfileUse[] = []) => {
  const changes: CatalogChange[] = [];
  const choices: { readonly url: string; readonly body: unknown }[] = [];
  const templates = ["plan-items", "plan-contracts", "receipts", "morning-reports"].map((name) => catalog(name, [SHAPE]));
  stubFetch(({ url, method, body }) => {
    if (method === "POST") {
      if (url.endsWith("/changes")) changes.push(body as CatalogChange);
      else choices.push({ url, body });
      return Response.json(url.endsWith("/changes") ? { said: "wrote it" } : body);
    }
    if (url === "/api/skills") return Response.json({ sources: [{ id: "personal", name: "", kind: "personal", path: "/skills", state: "ready", problem: null }], skills: ["pdf", "tidy"].map((key) => ({ source: "personal", key, description: `Use ${key}.`, folder: `/skills/${key}`, origin: null })), problems: [] });
    if (url === "/api/agents") return Response.json(overviewOf([]));
    if (url.includes("/profiles/review")) return Response.json({ profile: "", targets: [] });
    if (url.includes("/profile/reach")) return Response.json({ teammatesLack: [] });
    if (url.includes("/entry?")) {
      const key = new URL(url, "http://app").searchParams.get("key") ?? "";
      const found = profiles.entries.find((each) => each.key === key) ?? profile(key, key, { receipt: "gone" });
      return Response.json({ catalog: "profiles", entry: found, text: TEXT, problems: (profiles.problems ?? []).filter((problem) => problem.key === key) });
    }
    if (url.endsWith("/catalogs")) return Response.json({ catalogs: [...templates, catalog("profiles", profiles.entries, { factNames: Object.keys(PICKS), ...profiles })] });
    return Response.json({ projects });
  });
  return { changes, choices };
};

const show = (at = profilePath()) => {
  renderWithProviders(<RouterProvider router={createMemoryRouter([{ path: SETTINGS_PATH, element: <ProfilesSection /> }], { initialEntries: [at] })} />);
};
const card = async (key: string) => within(await screen.findByTestId(`profile-${key}`));
/** Opens a profile's menu and makes one of its choices. */
const choose = async (title: string, choice: string) => {
  await userEvent.click(await screen.findByRole("button", { name: `More for ${title}` }));
  await userEvent.click(await screen.findByRole("menuitem", { name: choice }));
};

describe("the profiles, in Settings", () => {
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  it("renames and describes a profile without touching what it picks", async () => {
    const { changes } = serve({ entries: [SHIPPED, NIGHT] });
    show();
    await choose("Night work", "Change its name and text");
    const form = within(await screen.findByTestId("entry-form"));
    await userEvent.clear(form.getByRole("textbox", { name: "Title" }));
    await userEvent.type(form.getByRole("textbox", { name: "Title" }), "Long nights");
    await userEvent.click(form.getByRole("button", { name: "Save" }));
    await waitFor(() => { expect(changes).toHaveLength(1); });
    expect(changes[0]).toMatchObject({ action: "save", scope: CATALOG_SCOPES.person, key: "night-work", title: "Long nights", description: "for long nights", facts: {} });
    expect(changes[0]?.text).toContain("Receipt: recommended");
    expect(changes[0]?.text).toContain("Keep it calm.");
  });

  it("asks before it closes over words that are not saved", async () => {
    serve({ entries: [SHIPPED, NIGHT] });
    show();
    await choose("Night work", "Change its name and text");
    const title = within(await screen.findByTestId("entry-form")).getByRole("textbox", { name: "Title" });
    await userEvent.type(title, " and days");
    await userEvent.keyboard("{Escape}");
    expect(title).toHaveValue("Night work and days");
    await userEvent.click(await screen.findByRole("button", { name: "Close without saving" }));
    await waitFor(() => { expect(screen.queryByTestId("entry-form")).toBeNull(); });
  });

  it("saves what a person writes in the raw text, not the parts it held before", async () => {
    const { changes } = serve({ entries: [SHIPPED, NIGHT] });
    show();
    await choose("Night work", "Change its name and text");
    const form = within(await screen.findByTestId("entry-form"));
    await userEvent.click(form.getByRole("switch", { name: "Edit the raw Markdown" }));
    const raw = form.getByRole("textbox", { name: "The entry's text" });
    await userEvent.clear(raw);
    await userEvent.type(raw, "Receipt: short");
    await userEvent.click(form.getByRole("button", { name: "Save" }));
    await waitFor(() => { expect(changes).toHaveLength(1); });
    expect(changes[0]).toMatchObject({ facts: {}, text: "# Night work — for long nights\nReceipt: short" });
  });

  it("starts a new profile with nothing in it", async () => {
    const { changes } = serve({ entries: [SHIPPED] });
    show();
    await userEvent.type(await screen.findByRole("textbox", { name: "New profile" }), "Quiet nights");
    await userEvent.click(screen.getByRole("button", { name: "Make it" }));
    await waitFor(() => { expect(changes).toEqual([expect.objectContaining({ action: "save", key: "quiet-nights", title: "Quiet nights", facts: {} })]); });
  });

  it("adds a part a person picks, and saves nothing until it is filled in", async () => {
    const { changes } = serve({ entries: [SHIPPED, entry("quiet", "Quiet")] });
    show();
    const quiet = await card("quiet");
    expect(quiet.queryAllByTestId("profile-part")).toHaveLength(0);
    await userEvent.click(quiet.getByRole("button", { name: "Add a part" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Commands it may not run" }));
    expect(quiet.getAllByTestId("profile-part")).toHaveLength(1);
    expect(changes).toHaveLength(0);
    await userEvent.type(quiet.getByRole("textbox", { name: "Commands it may not run" }), "git push{Enter}");
    await waitFor(() => { expect(changes).toEqual([expect.objectContaining({ action: "save", key: "quiet", facts: { forbiddenCommands: "git push" } })]); });
  });

  it("takes a part out of a profile, all the permissions together", async () => {
    const { changes } = serve({ entries: [SHIPPED, entry("quiet", "Quiet", { facts: [{ name: "containers", value: "allow" }, { name: "checks", value: "after every 3 items" }] })] });
    show();
    const quiet = await card("quiet");
    expect(quiet.getByRole("textbox", { name: "How many" })).toHaveValue("3");
    await userEvent.click(quiet.getByRole("button", { name: "Take out: Permissions" }));
    await waitFor(() => { expect(changes).toHaveLength(1); });
    expect(changes[0]?.facts).toEqual({ sudo: "", containers: "", "global-packages": "", daemons: "", "external-services": "" });
  });

  it("says when the checks run in the words the profile file takes", async () => {
    const { changes } = serve({ entries: [SHIPPED, entry("quiet", "Quiet", { facts: [{ name: "checks", value: "never" }] })] });
    show();
    await userEvent.click((await card("quiet")).getByRole("combobox", { name: "When the checks run" }));
    await userEvent.click(await screen.findByRole("option", { name: "Every so many minutes" }));
    await waitFor(() => { expect(changes[0]?.facts).toEqual({ checks: "every 30 minutes" }); });
  });

  it("answers what the plan room asks in the words the profile file takes", async () => {
    const { changes } = serve({ entries: [SHIPPED, entry("quiet", "Quiet", { facts: [{ name: "brainstorming", value: "edge-cases, research" }, { name: "evidence", value: "lines, check report" }, { name: "review", value: "after evidence, codex" }] })] });
    show();
    const quiet = await card("quiet");
    await userEvent.click(quiet.getByRole("checkbox", { name: "Order and risks" }));
    await userEvent.click(quiet.getByRole("checkbox", { name: "None" }));
    await userEvent.click(quiet.getByRole("combobox", { name: "A missing file" }));
    await userEvent.click(await screen.findByRole("option", { name: "Keeps the item open" }));
    await userEvent.click(quiet.getByRole("combobox", { name: "Review before an item is done" }));
    await userEvent.click(await screen.findByRole("option", { name: "Without waiting for evidence" }));
    await waitFor(() => { expect(changes.map(({ facts }) => facts)).toEqual([{ brainstorming: "edge-cases, ordering, research" }, { brainstorming: "none" }, { evidence: "lines, check block" }, { review: "without evidence, codex" }]); });
  });

  it("adds a skill to those a profile brings, and takes one away", async () => {
    const { changes } = serve({ entries: [SHIPPED, entry("quiet", "Quiet", { facts: [{ name: "skills", value: 'with personal/pdf with "team/my charts"' }] })] });
    show();
    const quiet = await card("quiet");
    await userEvent.click(await quiet.findByRole("combobox", { name: "Add a skill" }));
    await userEvent.click(await screen.findByRole("option", { name: /^tidy/ }));
    await userEvent.click(quiet.getByRole("button", { name: /pdf/ }));
    await waitFor(() => { expect(changes.map(({ facts }) => facts)).toEqual([{ skills: 'with personal/pdf with "team/my charts" with personal/tidy' }, { skills: 'with "team/my charts"' }]); });
  });

  it("offers only the parts a profile does not hold, those of the plan apart from those of its shift", async () => {
    serve({ entries: [SHIPPED, entry("quiet", "Quiet", { facts: [{ name: "skills", value: "with personal/pdf" }, { name: "checks", value: "never" }] })] });
    show();
    const quiet = await card("quiet");
    expect(quiet.getAllByTestId("profile-group").map((group) => [group.dataset.group, within(group).getAllByTestId("profile-part").map((part) => part.dataset.part)])).toEqual([["plan", ["skills"]], ["shift", ["checks"]]]);
    await userEvent.click(quiet.getByRole("button", { name: "Add a part" }));
    expect(await screen.findByRole("menuitem", { name: "Brainstorming" })).toBeVisible();
    expect(screen.queryByRole("menuitem", { name: "Skills" })).toBeNull();
    expect(screen.queryByRole("menuitem", { name: "When the checks run" })).toBeNull();
  });

  it("makes a copy of the profile a person asks to copy", async () => {
    const { changes } = serve({ entries: [SHIPPED, NIGHT] });
    show();
    await choose("Night work", "Make a copy");
    // The menu closes, and the name is written without a click on its field.
    await waitFor(() => { expect(screen.queryByRole("menu")).toBeNull(); });
    expect(screen.getByRole("textbox", { name: "New profile" })).toHaveFocus();
    await userEvent.keyboard("Weekend");
    await userEvent.click(screen.getByRole("button", { name: "Make it" }));
    await waitFor(() => { expect(changes).toHaveLength(2); });
    expect(changes).toEqual([expect.objectContaining({ action: "copy", key: "night-work", to: "weekend" }), expect.objectContaining({ action: "save", key: "weekend", title: "Weekend" })]);
  });

  it("deletes one after asking, naming the projects that use it, which then choose none", async () => {
    const { changes, choices } = serve({ entries: [SHIPPED, NIGHT] }, [{ id: "p1", name: "harbor", profile: "night-work", own: [] }, { id: "p2", name: "quarry", profile: null, own: [] }, { id: "p3", name: "tide", profile: "night-work", own: ["night-work"] }]);
    show();
    await choose("Night work", "Delete");
    const asked = await screen.findByRole("dialog", { name: "Delete Night work?" });
    expect(asked).toHaveTextContent("harbor");
    expect(asked).not.toHaveTextContent("quarry");
    // Its team keeps a profile of the same name, and that is the one it uses.
    expect(asked).not.toHaveTextContent("tide");
    expect(changes).toHaveLength(0);
    await userEvent.click(within(asked).getByRole("button", { name: "Delete" }));
    await waitFor(() => { expect(choices).toHaveLength(1); });
    expect(changes).toEqual([{ action: "delete", scope: CATALOG_SCOPES.person, key: "night-work" }]);
    expect(choices[0]).toMatchObject({ body: { profile: null } });
    expect(choices[0]?.url).toContain("p1");
  });

  it("keeps a project that has its own profile of the same name apart", async () => {
    serve({ entries: [SHIPPED, NIGHT] }, [{ id: "p3", name: "tide", profile: "night-work", own: ["night-work"] }]);
    show();
    const box = (await card("night-work")).getByRole("checkbox", { name: "tide" });
    expect(box).not.toBeChecked();
    expect(box).toBeDisabled();
    expect((await card("recommended")).getByRole("checkbox", { name: "tide" })).toBeEnabled();
  });

  it("offers no deletion of the one that comes with Nightshift", async () => {
    serve({ entries: [SHIPPED] });
    show();
    await userEvent.click(await screen.findByRole("button", { name: "More for Recommended" }));
    expect(await screen.findByRole("menuitem", { name: "Hide" })).toBeInTheDocument();
    expect(screen.queryByRole("menuitem", { name: "Delete" })).toBeNull();
  });

  it("keeps a hidden profile off the list until a person asks for it or a link names it", async () => {
    const { changes } = serve({ entries: [SHIPPED, { ...NIGHT, hiddenFor: [CATALOG_SCOPES.person] }] });
    show();
    await card("recommended");
    expect(screen.queryByTestId("profile-night-work")).toBeNull();
    await userEvent.click(screen.getByRole("switch", { name: "Show hidden" }));
    await choose("Night work", "Show again");
    await waitFor(() => { expect(changes).toEqual([{ action: "show", scope: CATALOG_SCOPES.person, key: "night-work" }]); });
    cleanup();
    show(profilePath("night-work"));
    expect(await screen.findByTestId("profile-night-work")).toHaveAttribute("data-asked", "true");
  });

  it("shows a profile again by the folder that hides it", async () => {
    const folder = { key: "nights", title: "Nights", description: "", source: CATALOG_SOURCES.person, heldBy: [CATALOG_SOURCES.person], hiddenFor: [CATALOG_SCOPES.person] };
    const { changes } = serve({ entries: [SHIPPED, { ...NIGHT, key: "nights/long", hiddenFor: [CATALOG_SCOPES.person] }], groups: [folder] });
    show(profilePath("nights/long"));
    await choose("Night work", "Show its whole folder again");
    await waitFor(() => { expect(changes).toEqual([{ action: "show", scope: CATALOG_SCOPES.person, key: "nights" }]); });
  });

  it("says when a profile names a template its catalog does not hold", async () => {
    serve({ entries: [SHIPPED, profile("night-work", "Night work", { receipt: "gone" })] });
    show();
    expect((await card("night-work")).getByText(/^gone is not in the catalog/)).toBeInTheDocument();
    expect((await card("recommended")).queryByText(/is not in the catalog/)).toBeNull();
  });

  it("opens a broken profile with its problem, to choose its parts again or delete it", async () => {
    const { changes } = serve({ entries: [SHIPPED], problems: [{ key: "torn", source: CATALOG_SOURCES.person, location: "/home/me/torn.md", line: 3, text: "names no receipt" }] });
    show();
    await userEvent.click(await screen.findByRole("button", { name: "Open it to fix it" }));
    const dialog = within(await screen.findByTestId("profile-dialog"));
    expect(await dialog.findByTestId("entry-problems")).toHaveTextContent("Line 3: names no receipt");
    await userEvent.click(dialog.getByRole("combobox", { name: "Receipt template" }));
    await userEvent.click(await screen.findByRole("option", { name: "Recommended shape" }));
    await userEvent.click(dialog.getByRole("button", { name: "Save" }));
    await waitFor(() => { expect(changes).toHaveLength(1); });
    expect(changes[0]).toMatchObject({ action: "save", key: "torn", facts: { receipt: "recommended" } });
  });

  it("deletes a broken profile after naming the projects that use it, which then choose none", async () => {
    const { changes, choices } = serve({ entries: [SHIPPED], problems: [{ key: "torn", source: CATALOG_SOURCES.person, location: "/home/me/torn.md", line: 3, text: "names no receipt" }] }, [{ id: "p1", name: "harbor", profile: "torn", own: [] }]);
    show();
    await userEvent.click(await screen.findByRole("button", { name: "Open it to fix it" }));
    await userEvent.click(await within(await screen.findByTestId("profile-dialog")).findByRole("button", { name: "Delete" }));
    const asked = await screen.findByRole("dialog", { name: "Delete torn?" });
    expect(asked).toHaveTextContent("harbor");
    await userEvent.click(within(asked).getByRole("button", { name: "Delete" }));
    await waitFor(() => { expect(choices).toMatchObject([{ body: { profile: null } }]); });
    expect(changes).toEqual([{ action: "delete", scope: CATALOG_SCOPES.person, key: "torn" }]);
  });
});
