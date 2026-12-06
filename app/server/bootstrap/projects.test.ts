import { mkdir, mkdtemp, readFile, realpath, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { AUTH } from "../../contracts/api.js";
import type { AddProjectResponse, FolderListing, FoundProjectsResponse, ProjectsResponse } from "../../contracts/projects.js";
import { PROJECT_PATHS } from "../../contracts/projects.js";
import { resolveFolder } from "../domain/folders.js";
import { loadConfig } from "../infrastructure/config.js";
import { type RunningApp, startApp } from "./start.js";

const pluginRoot = fileURLToPath(new URL("../../../plugins/nightshift", import.meta.url));

describe("adding projects from the app", () => {
  let root: string;
  let app: RunningApp;
  const listFile = () => join(root, "config", "nightshift", "projects.md");
  const call = (path: string, body?: unknown) =>
    fetch(`${app.url}${path}`, {
      method: body === undefined ? "GET" : "POST",
      headers: { [AUTH.headerName]: app.key, "content-type": "application/json" },
      ...(body === undefined ? {} : { body: JSON.stringify(body) }),
    });

  beforeEach(async () => {
    root = await mkdtemp(join(tmpdir(), "nightshift-projects-"));
    await mkdir(join(root, "work", "harbor", ".nightshift"), { recursive: true });
    await mkdir(join(root, "work", "fresh"), { recursive: true });
    await mkdir(join(root, "work", ".hidden"), { recursive: true });
    const env = { HOME: root, XDG_CONFIG_HOME: join(root, "config"), NIGHTSHIFT_PLUGIN_ROOT: pluginRoot };
    app = await startApp(loadConfig({ port: 0, openBrowser: false }, env, "linux"), { logger: false, env });
  });

  afterEach(async () => {
    await app.close();
    await rm(root, { recursive: true, force: true });
  });

  it("reads a typed folder from the home folder, and refuses a relative one", () => {
    expect(resolveFolder("~/work", "/home/ana")).toBe("/home/ana/work");
    expect(resolveFolder(" /srv/api/ ", "/home/ana")).toBe("/srv/api/");
    expect(() => resolveFolder("work/api", "/home/ana")).toThrow(/whole path/);
  });

  it("lists folders, marking the ones that hold Nightshift and leaving hidden ones out", async () => {
    const listing = (await (await call(`${PROJECT_PATHS.folders}?path=${encodeURIComponent("~/work")}`)).json()) as FolderListing;
    expect(listing.entries.map((entry) => [entry.name, entry.hasNightshift])).toEqual([
      ["fresh", false],
      ["harbor", true],
    ]);
    expect(listing.parent).toBe(root);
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
