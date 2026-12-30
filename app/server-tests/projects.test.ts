import { mkdir, readdir, readFile, realpath, rm, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { SHIFT_PATHS, SHIFT_STATES, type ShiftsResponse } from "../contracts/shifts.js";
import type { AddProjectResponse, FolderListing, FoundProjectsResponse, MigrateResponse, ProjectsResponse } from "../contracts/projects.js";
import { ADD_OUTCOMES, FOLDER_FILES_PARAM, PROJECT_PATHS } from "../contracts/projects.js";
import { call as callServer, pluginRoot, removeFolder, startServer, temporaryFolder, type RunningServer } from "./support/server.js";
import { readList } from "./support/lists.js";

describe("adding projects from the app", () => {
  let root: string;
  let app: RunningServer;
  const listFile = () => join(root, "config", "nightshift", "projects.md");
  const call = (path: string, body?: unknown) => callServer(app, path, body);

  beforeEach(async () => {
    root = await temporaryFolder("nightshift-projects-");
    await mkdir(join(root, "work", "harbor", ".nightshift"), { recursive: true });
    await writeFile(join(root, "work", "harbor", ".nightshift", "state-version"), "5\n");
    await mkdir(join(root, "work", "fresh"), { recursive: true });
    await mkdir(join(root, "work", ".hidden"), { recursive: true });
    const env = { HOME: root, XDG_CONFIG_HOME: join(root, "config"), NIGHTSHIFT_PLUGIN_ROOT: pluginRoot };
    app = await startServer(env);
  });

  afterEach(async () => {
    await app.close();
    await removeFolder(root);
  });

  it("reads a typed folder from the home folder, and refuses a relative one", async () => {
    const listing = (await (await call(`${PROJECT_PATHS.folders}?path=${encodeURIComponent("~/work/")}`)).json()) as FolderListing;
    expect(listing.path).toBe(join(root, "work"));
    const relative = await call(`${PROJECT_PATHS.folders}?path=${encodeURIComponent("work/api")}`);
    expect(relative.status).toBe(400);
  });

  it("lists folders, marking the ones that hold Nightshift and leaving hidden ones out", async () => {
    const listing = (await (await call(`${PROJECT_PATHS.folders}?path=${encodeURIComponent("~/work")}`)).json()) as FolderListing;
    expect(listing.entries.map((entry) => [entry.name, entry.hasNightshift])).toEqual([
      ["fresh", false],
      ["harbor", true],
    ]);
    expect(listing.parent).toBe(root);
  });

  it("lists a folder's files with the hidden ones when a file is picked", async () => {
    const harbor = join(root, "work", "harbor");
    await writeFile(join(harbor, ".env.test"), "PORT=1\n");
    const listing = (await (await call(`${PROJECT_PATHS.folders}?path=${encodeURIComponent("~/work/harbor")}&${FOLDER_FILES_PARAM}=1`)).json()) as FolderListing;
    expect(listing.files).toContainEqual({ name: ".env.test", path: join(harbor, ".env.test") });
    expect(listing.entries.map((entry) => entry.name)).toContain(".nightshift");
  });

  it("lists every subfolder of a crowded folder, none left out", async () => {
    const crowded = join(root, "crowded");
    const names = Array.from({ length: 700 }, (_, index) => `repo-${String(index).padStart(3, "0")}`);
    await Promise.all(names.map((name) => mkdir(join(crowded, name), { recursive: true })));
    const listing = (await (await call(`${PROJECT_PATHS.folders}?path=${encodeURIComponent(crowded)}`)).json()) as FolderListing;
    expect(listing.entries.map((entry) => entry.name)).toEqual(names);
  });

  it("previews an older project's migration, refuses it while a shift is at work, and then migrates it", async () => {
    const state = join(root, "work", "older", ".nightshift");
    const atWork = join(state, "runs", "night", "run", ".shift-armed");
    await mkdir(join(state, "runs", "night", "run"), { recursive: true });
    await writeFile(join(state, "state-version"), "3\n");
    await writeFile(join(state, "rules.json"), "{}\n");
    await writeFile(join(state, "runs", "night", "punch-list.md"), "# Punch List — Night\n\n## Items\n\n- [ ] **1. One.**\n");
    await writeFile(atWork, "");
    const added = (await (await call(PROJECT_PATHS.add, { path: join(root, "work", "older") })).json()) as AddProjectResponse;
    expect(added.project.state).toBe("older");
    const migrate = async (apply: boolean) => (await (await call(PROJECT_PATHS.migrate, { projectId: added.project.id, apply })).json()) as MigrateResponse;
    expect(await migrate(true)).toMatchObject({ done: false, able: false, atWork: [{ shift: "night", stopping: false }] });
    const stop = async (shift: string) => (await (await call(PROJECT_PATHS.stopToMigrate, { projectId: added.project.id, shift })).json()) as MigrateResponse;
    expect(await stop("dawn"), "another name stops nothing").toMatchObject({ able: false });
    expect(await stop("night")).toMatchObject({ able: true, atWork: [] });
    expect(await stop("night"), "a second stop finds it stopped").toMatchObject({ able: true, atWork: [] });
    const preview = await migrate(false);
    expect(preview).toMatchObject({ done: false, able: true, atWork: [], lists: 1, project: { state: "older" } });
    expect(preview.moves).toBeGreaterThan(0);
    expect(await migrate(true)).toMatchObject({ done: true, project: { state: "ready" } });
    expect(await readList(join(state, "shifts", "night"))).toContain("**1. One.**");
    const { shifts } = (await (await call(SHIFT_PATHS.shifts.replace(":projectId", added.project.id))).json()) as ShiftsResponse;
    expect(shifts, "it waits to be gone on with").toMatchObject([{ state: SHIFT_STATES.stopped, open: 1 }]);
  });

  it("counts the decisions an old list holds in a preview, and gives each a file once told to", async () => {
    const shift = join(root, "work", "harbor", ".nightshift", "archive", "2026-01-08-night", "inbox");
    await mkdir(shift, { recursive: true });
    await writeFile(join(shift, "parking-lot.md"), "# Parking lot\n\n---\n\n- Keep the name? · answered by Ada: yes\n- Which colour? · Default: blue\n");
    const added = (await (await call(PROJECT_PATHS.add, { path: join(root, "work", "harbor") })).json()) as AddProjectResponse;
    expect(added.project.state).toBe("ready");
    const migrate = async (apply: boolean) => (await (await call(PROJECT_PATHS.migrate, { projectId: added.project.id, apply })).json()) as MigrateResponse;
    expect(await migrate(false)).toMatchObject({ done: false, able: true, decisions: 2 });
    await expect(readdir(join(shift, "decisions"))).rejects.toMatchObject({ code: "ENOENT" });
    expect(await migrate(true)).toMatchObject({ done: true, decisions: 2 });
    expect(await readdir(join(shift, "decisions"))).toHaveLength(2);
    expect(await migrate(false)).toMatchObject({ decisions: 0 });
  });

  it("finds the projects the agents worked in through ns projects, and drops one once it is on the list", async () => {
    const sessions = join(root, ".claude", "projects", "-harbor");
    await mkdir(sessions, { recursive: true });
    await writeFile(join(sessions, "a.jsonl"), `${JSON.stringify({ type: "user", cwd: join(root, "work", "harbor", "src") })}\n`);
    const harbor = await realpath(join(root, "work", "harbor"));
    const found = (await (await call(PROJECT_PATHS.found)).json()) as FoundProjectsResponse;
    expect(found.projects).toEqual([{ name: "harbor", path: harbor }]);
    await call(PROJECT_PATHS.add, { path: harbor });
    expect(((await (await call(PROJECT_PATHS.found)).json()) as FoundProjectsResponse).projects).toEqual([]);
  });

  it("shows a project once with the repository whose link names it, and still answers to the repository's id", async () => {
    const harbor = await realpath(join(root, "work", "harbor"));
    const code = join(harbor, "code");
    await mkdir(code);
    const alone = (await (await call(PROJECT_PATHS.add, { path: code, own: true })).json()) as AddProjectResponse;
    await writeFile(join(code, ".nightshift-link"), `${harbor}\n`);
    const again = (await (await call(PROJECT_PATHS.add, { path: harbor })).json()) as AddProjectResponse;
    expect(again).toMatchObject({ outcome: ADD_OUTCOMES.already, project: { name: "harbor", path: harbor, state: "ready" } });

    const listed = (await (await call("/api/projects")).json()) as ProjectsResponse;
    expect(listed.projects.map((project) => [project.path, project.otherIds])).toEqual([[harbor, [alone.project.id]]]);
    expect((await call(SHIFT_PATHS.shifts.replace(":projectId", alone.project.id))).status).toBe(200);
    const listing = (await (await call(`${PROJECT_PATHS.folders}?path=${encodeURIComponent(harbor)}`)).json()) as FolderListing;
    expect(listing.projectId).toBe(again.project.id);
    expect(listing.entries.map((entry) => entry.projectId)).toEqual([again.project.id]);

    expect((await call(PROJECT_PATHS.remove, { projectId: alone.project.id })).status).toBe(204);
    expect(((await (await call("/api/projects")).json()) as ProjectsResponse).projects).toEqual([]);
  });

  it("names the project a folder is inside, and adds the folder only when told that it is one of its own", async () => {
    const docs = join(root, "work", "harbor", "docs");
    await mkdir(docs);
    const inside = (await (await call(PROJECT_PATHS.add, { path: docs })).json()) as AddProjectResponse;
    expect(inside).toMatchObject({ outcome: ADD_OUTCOMES.inside, project: { name: "harbor" } });
    expect(((await (await call("/api/projects")).json()) as ProjectsResponse).projects).toEqual([]);
    const own = (await (await call(PROJECT_PATHS.add, { path: docs, own: true })).json()) as AddProjectResponse;
    expect(own).toMatchObject({ outcome: ADD_OUTCOMES.added, project: { name: "docs" } });
  });

  it("adds a folder through ns projects, and removes it again", async () => {
    const added = (await (await call(PROJECT_PATHS.add, { path: join(root, "work", "harbor") })).json()) as AddProjectResponse;
    expect(added.project).toMatchObject({ name: "harbor", state: "ready" });
    expect(await readFile(listFile(), "utf8")).toContain(join(root, "work", "harbor"));

    const fresh = (await (await call(PROJECT_PATHS.add, { path: "~/work/fresh" })).json()) as AddProjectResponse;
    expect(fresh.project).toMatchObject({ name: "fresh", state: "not-set-up" });

    const gone = await call(PROJECT_PATHS.add, { path: join(root, "work", "nowhere") });
    expect(gone.status).toBe(400);

    await expect.poll(async () => ((await (await call("/api/projects")).json()) as ProjectsResponse).projects.length, { timeout: 5_000 }).toBe(2);
    await rm(join(root, "work", "fresh"), { recursive: true });
    const listed = (await (await call("/api/projects")).json()) as ProjectsResponse;
    expect(listed.projects.find((project) => project.name === "fresh")?.state).toBe("missing");
    expect((await call(PROJECT_PATHS.remove, { projectId: added.project.id })).status).toBe(204);
    expect(await readFile(listFile(), "utf8")).not.toContain(join(root, "work", "harbor"));
  });
});
