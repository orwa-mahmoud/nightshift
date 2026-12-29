import { execFile } from "node:child_process";
import { access, mkdir, readFile, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { promisify } from "node:util";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { ERROR_CODES } from "../contracts/api.js";
import { CATALOG_ACTIONS, CATALOG_FOLDER_STANDINGS, CATALOG_REFUSALS, CATALOG_SCOPES, CATALOG_SOURCES, CATALOGS_PATHS, COPY_FATES, COPY_KINDS } from "../contracts/catalogs.js";
import type { Catalog, CatalogChange, CatalogChangeResult, CatalogCopiesResponse, CatalogEntryDetail, CatalogFoldersResponse, CatalogRefusedBody, CatalogsResponse, ProfileReach, ProfileUsesResponse } from "../contracts/catalogs.js";
import type { PermissionsResponse } from "../contracts/plans.js";
import { call, pluginRoot, projectIdOf, removeFolder, startServer, temporaryFolder, type RunningServer } from "./support/server.js";
import { readList } from "./support/lists.js";

const GATE = "\n## Detect\n\nA lint config at the top level.\n\nMatch: stack\n";
const exists = (path: string): Promise<boolean> => access(path).then(() => true, () => false);

describe("the catalogs page", () => {
  let root: string;
  let app: RunningServer;
  let project: string;
  let projectId: string;
  let teamGates: string;
  let myGates: string;

  const send = (path: string, body?: unknown) =>
    call(app, path, body);
  const catalogOf = async (name: string): Promise<Catalog> => {
    const all = (await (await send(`/api/projects/${projectId}/catalogs`)).json()) as CatalogsResponse;
    const found = all.catalogs.find((catalog) => catalog.name === name);
    if (found === undefined) throw new Error(`no ${name} catalog in ${all.catalogs.map((catalog) => catalog.name).join(", ")}`);
    return found;
  };
  const change = (catalog: string, body: CatalogChange) => send(`/api/projects/${projectId}/catalogs/${catalog}/changes`, body);
  const entryOf = async (catalog: string, key: string) =>
    send(`/api/projects/${projectId}/catalogs/${catalog}/entry?key=${encodeURIComponent(key)}`);

  beforeEach(async () => {
    root = await temporaryFolder("nightshift-catalogs-");
    project = join(root, "work");
    const state = join(project, ".nightshift");
    teamGates = join(state, "catalogs/gates");
    const config = join(root, "config");
    myGates = join(config, "nightshift/catalogs/gates");
    await mkdir(join(teamGates, "house"), { recursive: true });
    await mkdir(join(myGates, "mine"), { recursive: true });
    await mkdir(join(state, "plans"), { recursive: true });
    await writeFile(join(state, "state-version"), "5\n");
    await writeFile(join(state, "rules.json"), await readFile(join(pluginRoot, "config/nightshift-rules-template.json")));
    await writeFile(join(teamGates, "house/lint.md"), `# House lint — the team's linter${GATE}`);
    await writeFile(join(teamGates, "house/broken.md"), "# Broken — no match line\n\n## Detect\n\nMatch: sometimes\n");
    await writeFile(join(myGates, "mine/quick.md"), `# Quick — my own fast check${GATE}`);
    await writeFile(join(config, "nightshift", "projects.md"), `${project}\n`);
    app = await startServer({ HOME: root, XDG_CONFIG_HOME: config, NIGHTSHIFT_PLUGIN_ROOT: pluginRoot });
    projectId = projectIdOf(project);
  });

  afterEach(async () => {
    await app.close();
    await removeFolder(root);
  });

  describe("a profile only the person has", () => {
    const git = (folder: string, ...args: string[]) => promisify(execFile)("git", ["-c", "user.name=mina", "-c", "user.email=mina@example.com", ...args], { cwd: folder });
    const reach = (id: string, key: string) => `${CATALOGS_PATHS.profileReach.replace(":projectId", id)}?key=${key}`;
    const lacking = async (key: string) => ((await (await send(reach(projectId, key))).json()) as ProfileReach).teammatesLack.map((entry) => `${entry.catalog}/${entry.key}`);
    const share = async () => {
      await git(project, "init", "-q");
      await writeFile(join(project, ".nightshift/.gitignore"), "/runtime/\n");
    };

    beforeEach(async () => {
      const mine = join(root, "config/nightshift/catalogs");
      await mkdir(join(mine, "profiles"), { recursive: true });
      await mkdir(join(mine, "receipts"), { recursive: true });
      await writeFile(join(mine, "receipts/brief.md"), "# Brief — a few lines\n\n## What was delivered\n\nTwo lines at most.\n");
      await writeFile(join(mine, "profiles/night.md"), "# Night\n\nReceipt: brief\nPlan item: recommended\nContainers: deny\n");
    });

    it("is said to be missing for teammates, and once copied works in a second clone with the template it names", async () => {
      await share();
      expect(await lacking("night")).toEqual(["receipts/brief", "profiles/night"]);
      expect(await lacking("no-push")).toEqual([]);
      const copied = await send(CATALOGS_PATHS.profileReach.replace(":projectId", projectId), { profile: "night" });
      expect(copied.status).toBe(200);
      expect(await copied.json()).toEqual({ teammatesLack: [] });
      await git(project, "add", "-A");
      await git(project, "commit", "-qm", "share the profile");
      const second = join(root, "second");
      await git(root, "clone", "-q", project, second);
      const theirs = join(root, "theirs");
      await mkdir(join(theirs, "nightshift"), { recursive: true });
      await writeFile(join(theirs, "nightshift/projects.md"), `${second}\n`);
      const teammate = await startServer({ HOME: theirs, XDG_CONFIG_HOME: theirs, NIGHTSHIFT_PLUGIN_ROOT: pluginRoot });
      try {
        const id = projectIdOf(second);
        expect((await call(teammate, `/api/projects/${id}/profile`, { profile: "night" })).status).toBe(200);
        const allowed = (await (await call(teammate, `/api/projects/${id}/permissions`)).json()) as PermissionsResponse;
        expect(allowed.permissions.find((each) => each.category === "containers")).toEqual({ category: "containers", allowed: false, by: "profile", profile: "Night" });
        const all = (await (await call(teammate, `/api/projects/${id}/catalogs`)).json()) as CatalogsResponse;
        expect(all.catalogs.find((catalog) => catalog.name === "receipts")?.entries.find((entry) => entry.key === "brief")?.source).toBe(CATALOG_SOURCES.team);
      } finally {
        await teammate.close();
      }
    });

    it("says nothing where the project shares no records, or keeps its catalogs personal", async () => {
      expect(await lacking("night")).toEqual([]);
      await share();
      await writeFile(join(project, ".nightshift/.gitignore"), "/runtime/\n/catalogs/\n");
      expect(await lacking("night")).toEqual([]);
    });
  });

  it("shows each catalog as a tree from its three sources, with a broken entry's problem and line", async () => {
    const all = (await (await send(`/api/projects/${projectId}/catalogs`)).json()) as CatalogsResponse;
    expect(all.catalogs.map((catalog) => catalog.name)).toEqual(["shifts", "evidence", "gates", "edge-cases", "receipts", "plan-items", "plan-contracts", "morning-reports", "profiles", "priorities", "tags"]);
    for (const catalog of all.catalogs) expect(catalog.entries.some((entry) => entry.source === CATALOG_SOURCES.shipped)).toBe(true);
    const gates = await catalogOf("gates");
    const sources = new Set(gates.entries.map((entry) => entry.source));
    expect([...sources].sort()).toEqual([CATALOG_SOURCES.person, CATALOG_SOURCES.shipped, CATALOG_SOURCES.team].sort());
    const lint = gates.entries.find((entry) => entry.key === "house/lint");
    expect(lint).toMatchObject({
      title: "House lint",
      description: "the team's linter",
      when: "A lint config at the top level.",
      facts: [{ name: "match", value: "stack" }],
      source: CATALOG_SOURCES.team,
      location: ".nightshift/catalogs/gates/house/lint.md",
      hiddenFor: [],
    });
    expect(gates.groups.find((group) => group.key === "house")).toMatchObject({ heldBy: [CATALOG_SOURCES.team] });
    expect(gates.groups.find((group) => group.key === "languages")?.heldBy).toContain(CATALOG_SOURCES.shipped);
    expect(gates.entries.some((entry) => entry.key === "house/broken")).toBe(false);
    expect(gates.problems).toContainEqual({
      key: "house/broken",
      source: CATALOG_SOURCES.team,
      location: ".nightshift/catalogs/gates/house/broken.md",
      line: 5,
      text: "invalid match: it is stack, plugin or fallback",
    });
    const broken = (await (await entryOf("gates", "house/broken")).json()) as CatalogEntryDetail;
    expect(broken.text).toContain("Match: sometimes");
    expect(broken.problems.map((problem) => problem.line)).toEqual([5]);
    expect((await entryOf("gates", "house/nothing")).status).toBe(404);
  });

  it("tells what each folder the project's settings name brings, and which of them cannot be read", async () => {
    await mkdir(join(project, "checks"), { recursive: true });
    await writeFile(join(project, "checks", "spelling.md"), `# Spelling — the words we use${GATE}`);
    await writeFile(join(project, "checks", "loose.md"), "# Loose — no match line\n\n## Detect\n\nMatch: sometimes\n");
    await writeFile(join(project, "notes.md"), "notes\n");
    const rules = join(project, ".nightshift", "rules.json");
    await writeFile(rules, JSON.stringify({ ...(JSON.parse(await readFile(rules, "utf8")) as object), catalogs: { gates: { paths: ["checks", "gone", "notes.md"] } } }));
    const read = (await (await send(CATALOGS_PATHS.folders.replace(":projectId", projectId).replace(":catalog", "gates"))).json()) as CatalogFoldersResponse;
    expect(read.setting).toBe("catalogs.gates.paths");
    expect(read.from).toBe(project);
    expect(read.folders.map(({ folder, standing }) => [folder, standing])).toEqual([
      ["checks", CATALOG_FOLDER_STANDINGS.readable],
      ["gone", CATALOG_FOLDER_STANDINGS.missing],
      ["notes.md", CATALOG_FOLDER_STANDINGS.unreadable],
    ]);
    expect(read.folders[0]).toMatchObject({ entries: [{ key: "spelling", title: "Spelling", description: "the words we use" }], problems: [{ key: "loose" }] });
    expect(read.template).toEqual({ setting: "catalogs.gates.template", file: null, found: true });
  });

  it("reads a folder and a template set for every project in this one, and refuses a path no other project could follow", async () => {
    const shared = join(root, "shared");
    await mkdir(shared, { recursive: true });
    await writeFile(join(shared, "spelling.md"), `# Spelling — the words we use${GATE}`);
    await writeFile(join(root, "start.md"), "# Mine — how I start\n");
    const common = CATALOGS_PATHS.commonFolders.replace(":catalog", "gates");
    const set = (await (await send(common, { paths: [shared], template: join(root, "start.md") })).json()) as CatalogFoldersResponse;
    expect(set).toMatchObject({ setting: null, folders: [{ folder: shared, standing: CATALOG_FOLDER_STANDINGS.readable, entries: [{ key: "spelling" }] }], template: { file: join(root, "start.md"), found: true } });
    expect((await catalogOf("gates")).entries.find((entry) => entry.key === "spelling")).toMatchObject({ source: CATALOG_SOURCES.folder, forAll: true });
    expect(await (await send(common, { paths: ["checks"] })).json()).toMatchObject({ reason: CATALOG_REFUSALS.refused });
    expect(((await (await send(common)).json()) as CatalogFoldersResponse).folders).toHaveLength(1);
  });

  it("names the copies the projects hold, and takes out only the one chosen", async () => {
    const shipped = (await (await entryOf("gates", "none")).json()) as CatalogEntryDetail;
    const copy = join(teamGates, "none.md");
    await writeFile(copy, shipped.text);
    const { copies } = (await (await send(CATALOGS_PATHS.copies)).json()) as CatalogCopiesResponse;
    expect(copies).toMatchObject([{ projectId, catalog: "gates", kind: COPY_KINDS.entry, fate: COPY_FATES.shared, forTeam: false }]);
    expect(await exists(copy), "naming one takes nothing").toBe(true);
    const left = (await (await send(CATALOGS_PATHS.copies, { copies: copies.map((each) => ({ projectId: each.projectId, id: each.id })) })).json()) as CatalogCopiesResponse;
    expect(left.copies).toEqual([]);
    expect(await exists(copy)).toBe(false);
    expect(await exists(join(teamGates, "house/lint.md")), "an entry only this project has stays").toBe(true);
    expect((await catalogOf("gates")).entries.find((entry) => entry.key === "none")).toMatchObject({ source: CATALOG_SOURCES.shipped, forAll: true });
  });

  it("moves an entry to its new folder and copies a shipped one into the team's catalog", async () => {
    const moved = await change("gates", { action: CATALOG_ACTIONS.move, scope: CATALOG_SCOPES.team, key: "house/lint", to: "quality/lint" });
    expect(moved.status).toBe(200);
    expect(((await moved.json()) as CatalogChangeResult).said).toContain("moved ");
    expect(await exists(join(teamGates, "house/lint.md"))).toBe(false);
    expect(await readFile(join(teamGates, "quality/lint.md"), "utf8")).toBe(`# House lint — the team's linter${GATE}`);

    const gates = await catalogOf("gates");
    const shipped = gates.entries.find((entry) => entry.source === CATALOG_SOURCES.shipped);
    if (shipped === undefined) throw new Error("the plugin ships no gate");
    const copied = await change("gates", { action: CATALOG_ACTIONS.copy, scope: CATALOG_SCOPES.team, key: shipped.key });
    expect(copied.status).toBe(200);
    const after = (await catalogOf("gates")).entries.find((entry) => entry.key === shipped.key);
    expect(after).toMatchObject({ source: CATALOG_SOURCES.team, replaced: [CATALOG_SOURCES.shipped] });
    expect(after?.location.startsWith(".nightshift/catalogs/gates/")).toBe(true);
    expect(await readFile(join(project, after?.location ?? ""), "utf8")).toBe(await readFile(join(pluginRoot, shipped.location.slice(shipped.location.indexOf("skills/"))), "utf8"));

    const again = await change("gates", { action: CATALOG_ACTIONS.copy, scope: CATALOG_SCOPES.team, key: shipped.key });
    expect(again.status).toBe(409);
    expect((await again.json()) as CatalogRefusedBody).toMatchObject({ error: ERROR_CODES.catalogRefused, reason: CATALOG_REFUSALS.taken });
  });

  it("says which profiles a project answers from its own catalog, beside the one it chose", async () => {
    const shipped = (await catalogOf("profiles")).entries[0];
    if (shipped === undefined) throw new Error("the plugin ships no profile");
    for (const [scope, to] of [[CATALOG_SCOPES.person, "nights"], [CATALOG_SCOPES.person, "mine"], [CATALOG_SCOPES.team, "nights"]] as const) {
      expect((await change("profiles", { action: CATALOG_ACTIONS.copy, scope, key: shipped.key, to })).status).toBe(200);
    }
    expect((await send(CATALOGS_PATHS.projectProfile.replace(":projectId", projectId), { profile: "nights" })).status).toBe(200);
    const uses = (await (await send(CATALOGS_PATHS.profileUses)).json()) as ProfileUsesResponse;
    expect(uses.projects).toEqual([{ id: projectId, name: "work", profile: "nights", own: ["nights"] }]);
  });

  it("hides for the person alone, and for the team in the project", async () => {
    const hidden = await change("gates", { action: CATALOG_ACTIONS.hide, scope: CATALOG_SCOPES.person, key: "house/lint" });
    expect(hidden.status).toBe(200);
    expect(await readFile(join(myGates, ".hidden"), "utf8")).toBe("house/lint\n");
    expect(await exists(join(teamGates, ".hidden"))).toBe(false);
    expect((await catalogOf("gates")).entries.find((entry) => entry.key === "house/lint")?.hiddenFor).toEqual([CATALOG_SCOPES.person]);
    await change("gates", { action: CATALOG_ACTIONS.show, scope: CATALOG_SCOPES.person, key: "house/lint" });
    expect((await catalogOf("gates")).entries.find((entry) => entry.key === "house/lint")?.hiddenFor).toEqual([]);
    await change("gates", { action: CATALOG_ACTIONS.hide, scope: CATALOG_SCOPES.team, key: "mine/quick" });
    expect(await readFile(join(teamGates, ".hidden"), "utf8")).toBe("mine/quick\n");
    expect((await catalogOf("gates")).entries.find((entry) => entry.key === "mine/quick")?.hiddenFor).toEqual([CATALOG_SCOPES.team]);
  });

  it("saves an edit to the entry's file and refuses a broken one with the problem and its line", async () => {
    const open = (await (await entryOf("gates", "house/lint")).json()) as CatalogEntryDetail;
    expect(open.text).toBe(`# House lint — the team's linter${GATE}`);
    const saved = await change("gates", {
      action: CATALOG_ACTIONS.save,
      scope: CATALOG_SCOPES.team,
      key: "house/lint",
      title: "Lint",
      description: "ours",
      facts: { match: "plugin" },
      text: `${open.text}\nRun it before each commit.\n`,
    });
    expect(saved.status).toBe(200);
    const file = join(teamGates, "house/lint.md");
    expect(await readFile(file, "utf8")).toBe("# Lint — ours\n## Detect\n\nA lint config at the top level.\n\nMatch: plugin\n\nRun it before each commit.\n");
    expect((await catalogOf("gates")).entries.find((entry) => entry.key === "house/lint")).toMatchObject({ title: "Lint", facts: [{ name: "match", value: "plugin" }] });

    const before = await readFile(file, "utf8");
    const refused = await change("gates", { action: CATALOG_ACTIONS.save, scope: CATALOG_SCOPES.team, key: "house/lint", text: "# Lint — ours\n\nMatch: never\n" });
    expect(refused.status).toBe(400);
    const body = (await refused.json()) as CatalogRefusedBody;
    expect(body.error).toBe(ERROR_CODES.catalogBroken);
    expect(body.problems).toEqual([{ key: null, source: null, location: null, line: 3, text: "invalid match: it is stack, plugin or fallback" }]);
    expect(await readFile(file, "utf8")).toBe(before);
  });

  it("deletes the team's entry, never a shipped one, which is hidden instead", async () => {
    const gone = await change("gates", { action: CATALOG_ACTIONS.remove, scope: CATALOG_SCOPES.team, key: "house/lint" });
    expect(gone.status).toBe(200);
    expect(await exists(join(teamGates, "house/lint.md"))).toBe(false);

    const gates = await catalogOf("gates");
    const shipped = gates.entries.find((entry) => entry.source === CATALOG_SOURCES.shipped);
    if (shipped === undefined) throw new Error("the plugin ships no gate");
    const shippedFile = join(pluginRoot, shipped.location.slice(shipped.location.indexOf("skills/")));
    const refused = await change("gates", { action: CATALOG_ACTIONS.remove, scope: CATALOG_SCOPES.team, key: shipped.key });
    expect(refused.status).toBe(409);
    expect((await refused.json()) as CatalogRefusedBody).toMatchObject({ error: ERROR_CODES.catalogRefused, reason: CATALOG_REFUSALS.missing });
    expect(await exists(shippedFile)).toBe(true);
    await change("gates", { action: CATALOG_ACTIONS.hide, scope: CATALOG_SCOPES.team, key: shipped.key });
    expect((await catalogOf("gates")).entries.find((entry) => entry.key === shipped.key)?.hiddenFor).toEqual([CATALOG_SCOPES.team]);
    expect(await exists(shippedFile)).toBe(true);
  });

  it("makes a folder, starts an entry from the template and puts a ready shift into a plan", async () => {
    const folder = await change("gates", { action: CATALOG_ACTIONS.folder, scope: CATALOG_SCOPES.team, key: "rules", title: "Rules", description: "what we hold to" });
    expect(folder.status).toBe(200);
    expect((await catalogOf("gates")).groups.find((group) => group.key === "rules")).toMatchObject({ title: "Rules", description: "what we hold to", source: CATALOG_SOURCES.team });
    const bad = await change("gates", { action: CATALOG_ACTIONS.folder, scope: CATALOG_SCOPES.team, key: "Not A Key" });
    expect(bad.status).toBe(409);
    expect((await bad.json()) as CatalogRefusedBody).toMatchObject({ reason: CATALOG_REFUSALS.key });

    const started = await change("shifts", { action: CATALOG_ACTIONS.create, scope: CATALOG_SCOPES.person, key: "mine/polish" });
    expect(started.status).toBe(200);
    expect(await readFile(join(root, "config/nightshift/catalogs/shifts/mine/polish.md"), "utf8")).toBe(await readFile(join(pluginRoot, "skills/nightshift/references/templates/shift-entry.md"), "utf8"));

    const shifts = await catalogOf("shifts");
    expect(shifts.ready).toBe(true);
    const ready = shifts.entries.find((entry) => entry.source === CATALOG_SOURCES.shipped);
    if (ready === undefined) throw new Error("the plugin ships no shift");
    const used = await change("shifts", { action: CATALOG_ACTIONS.use, scope: CATALOG_SCOPES.team, key: ready.key, plan: "Next week" });
    expect(used.status).toBe(200);
    const said = ((await used.json()) as CatalogChangeResult).said.split(" ");
    expect(said[0]).toBe("added");
    const plan = await readList(join(project, ".nightshift/plans/next-week"));
    expect(plan).toContain(`<!-- id: ${said[1] ?? ""} -->`);
    const refused = await change("gates", { action: CATALOG_ACTIONS.use, scope: CATALOG_SCOPES.team, key: "house/lint", plan: "Next week" });
    expect(refused.status).toBe(409);
  });
});
