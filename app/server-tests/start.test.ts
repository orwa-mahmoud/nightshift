import { mkdir, mkdtemp, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { API_PATHS, AUTH } from "../contracts/api.js";
import { EVENT_TYPES } from "../contracts/events.js";
import type { ProjectsResponse } from "../contracts/projects.js";
import { nextEvent, type RunningServer, startServer } from "./support/server.js";

const WATCH_START_MS = 300;

const getProjects = async (app: RunningServer): Promise<ProjectsResponse> => {
  const response = await fetch(`${app.url}${API_PATHS.projects}`, { headers: { [AUTH.headerName]: app.key } });
  expect(response.status).toBe(200);
  return (await response.json()) as ProjectsResponse;
};

describe("the running app", () => {
  let root: string;
  let app: RunningServer;
  let projectPath: string;
  let listPath: string;

  beforeEach(async () => {
    root = await mkdtemp(join(tmpdir(), "nightshift-app-"));
    projectPath = join(root, "work", "api");
    await mkdir(join(projectPath, ".nightshift", "runs"), { recursive: true });
    const config = join(root, "config");
    await mkdir(join(config, "nightshift"), { recursive: true });
    listPath = join(config, "nightshift", "projects.md");
    await writeFile(listPath, `${projectPath}\n${join(root, "gone")}\n`);
    const env = { HOME: root, XDG_CONFIG_HOME: config };
    app = await startServer(env);
  });

  afterEach(async () => {
    await app.close();
    await rm(root, { recursive: true, force: true });
  });

  it("lists the projects in the person's list, with a missing folder marked missing", async () => {
    const body = await getProjects(app);
    expect(body.listPath).toBe(listPath);
    expect(body.projects.map((project) => [project.name, project.state])).toEqual([
      ["api", "ready"],
      ["gone", "missing"],
    ]);
  });

  it("streams a changed record to the screen", async () => {
    const changed = ".nightshift/runs/punch-list.md";
    // The watch may first report the folders this test just created; wait for the record itself.
    const stream = await nextEvent(app, (event) => event.type === EVENT_TYPES.recordsChanged && event.paths.includes(changed));
    // A watch on macOS takes a moment to start; a change in that moment is not reported.
    await new Promise((resolve) => setTimeout(resolve, WATCH_START_MS));
    await writeFile(join(projectPath, changed), "# Punch List — test\n");
    const event = await stream.event;
    stream.close();
    expect(event.type).toBe(EVENT_TYPES.recordsChanged);
  });

  it("shows a project added to the list without a restart", async () => {
    const added = join(root, "work", "web");
    await mkdir(join(added, ".nightshift"), { recursive: true });
    const stream = await nextEvent(app, (event) => event.type === EVENT_TYPES.projectsChanged);
    await new Promise((resolve) => setTimeout(resolve, WATCH_START_MS));
    await writeFile(listPath, `${projectPath}\n${added}\n`);
    await stream.event;
    stream.close();
    // An announcement may belong to the list written before the app started; read until it settles.
    const deadline = Date.now() + 5_000;
    let names: string[] = [];
    while (Date.now() < deadline) {
      names = (await getProjects(app)).projects.map((project) => project.name);
      if (names.includes("web")) break;
      await new Promise((resolve) => setTimeout(resolve, 100));
    }
    expect(names).toEqual(["api", "web"]);
  });

  it("refuses the API without the key", async () => {
    const response = await fetch(`${app.url}${API_PATHS.projects}`);
    expect(response.status).toBe(401);
  });
});

describe("closing the app", () => {
  it("finishes while a screen still holds the live stream", async () => {
    const root = await mkdtemp(join(tmpdir(), "nightshift-close-"));
    const env = { HOME: root, XDG_CONFIG_HOME: join(root, "config") };
    const app = await startServer(env);
    const stream = await nextEvent(app, () => false);
    const closed = await Promise.race([
      app.close().then(() => "closed"),
      new Promise((resolve) => setTimeout(() => { resolve("still open"); }, 3_000)),
    ]);
    stream.close();
    await rm(root, { recursive: true, force: true });
    expect(closed).toBe("closed");
  });
});
