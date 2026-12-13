import type { AgentsOverview } from "@contracts/agents";
import type { FolderListing, ProjectsResponse } from "@contracts/projects";
import { ActionCatalog } from "@shared/catalog/catalog";
import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { renderWithProviders } from "../../../test/render";
import { stubFetch } from "../../../test/fetch-stub";
import { ProjectsPage } from "./ProjectsPage";
import { overviewOf } from "../../../test/agents";

const PROJECTS: ProjectsResponse = {
  listPath: "/home/ana/.config/nightshift/projects.md",
  projects: [
    { id: "p1", name: "harbor", path: "/work/harbor", state: "ready" },
    { id: "p2", name: "fresh", path: "/work/fresh", state: "not-set-up" },
    { id: "p3", name: "gone", path: "/work/gone", state: "missing" },
  ],
};
const FOLDERS: FolderListing = {
  path: "/work",
  parent: "/",
  home: "/home/ana",
  entries: [
    { name: "harbor", path: "/work/harbor", hasNightshift: true },
    { name: "third", path: "/work/third", hasNightshift: false },
  ],
  cut: false,
};
const NO_PLUGIN: AgentsOverview = overviewOf([], { runtime: { state: "missing", source: null, root: null, version: null, detail: null } });
const FOUND = {
  projects: [
    { name: "harbor", path: "/work/harbor" },
    { name: "keel", path: "/work/keel" },
  ],
};

let posts: { url: string; body: unknown }[];
let listed: ProjectsResponse;
let foundAnswer: () => Response | Promise<Response>;

const json = (body: unknown) => new Response(JSON.stringify(body), { status: 200 });

const start = () => {
  const catalog = new ActionCatalog();
  renderWithProviders(
    <MemoryRouter>
      <ProjectsPage />
    </MemoryRouter>,
    { catalog },
  );
  return catalog;
};

describe("the projects screen", () => {
  beforeEach(() => {
    posts = [];
    listed = PROJECTS;
    foundAnswer = () => json(FOUND);
    stubFetch(({ url, method, body }) => {
      if (method === "POST") {
        posts.push({ url, body });
        if (url === "/api/projects/add") return json({ project: { id: "p4", name: "third", path: "/work/third", state: "ready" } });
        return new Response(null, { status: 204 });
      }
      if (url.startsWith("/api/projects/folders")) return json(FOLDERS);
      if (url === "/api/projects/found") return foundAnswer();
      if (url === "/api/agents") return json(NO_PLUGIN);
      if (url === "/api/plugin") return json({ installed: true, root: "/p", version: "0.53.0" });
      return json(listed);
    });
  });

  afterEach(() => vi.unstubAllGlobals());

  it("adds a folder picked from the server's listing", async () => {
    start();
    await userEvent.hover(await screen.findByRole("button", { name: "About this page" }));
    expect(await screen.findByText("Nightshift 0.53.0 found")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Add a project" }));
    const third = (await screen.findAllByTestId("folder-row")).find((row) => row.textContent.includes("third"));
    if (third === undefined) throw new Error("the third folder is not listed");
    await userEvent.click(third.querySelector("button:last-of-type") ?? third);
    await waitFor(() => { expect(posts).toContainEqual({ url: "/api/projects/add", body: { path: "/work/third" } }); });
    expect(await screen.findByText("third is on your list.")).toBeInTheDocument();
  });

  it("sends a person to the agents screen when no agent can set a project up", async () => {
    start();
    await userEvent.click(await screen.findByRole("button", { name: "Set up Nightshift in fresh" }));
    expect(await screen.findByText(/None of your agents has the Nightshift plugin yet/)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Open the agents screen" })).toHaveAttribute("href", "/agents");
  });

  it("offers the projects the agents already worked in when the list is empty, and adds the ticked ones", async () => {
    listed = { listPath: PROJECTS.listPath, projects: [] };
    start();
    const found = await screen.findByTestId("found-projects");
    expect(found).toHaveTextContent("Projects you already work in");
    await userEvent.click(screen.getByRole("checkbox", { name: /keel/ }));
    await userEvent.click(screen.getByRole("button", { name: "Add selected" }));
    await waitFor(() => { expect(posts).toEqual([{ url: "/api/projects/add", body: { path: "/work/harbor" } }]); });
  });

  it("shows the hint's shape while the agents' records are read, then what they hold", async () => {
    listed = { listPath: PROJECTS.listPath, projects: [] };
    let answer: (response: Response) => void = () => undefined;
    foundAnswer = () => new Promise<Response>((resolve) => { answer = resolve; });
    start();
    expect(await screen.findByTestId("found-projects-loading")).toBeInTheDocument();
    answer(json(FOUND));
    expect(await screen.findByTestId("found-projects")).toHaveTextContent("keel");
    expect(screen.queryByTestId("found-projects-loading")).not.toBeInTheDocument();
  });

  it("says so when it cannot look for the projects", async () => {
    listed = { listPath: PROJECTS.listPath, projects: [] };
    foundAnswer = () => new Response(JSON.stringify({ error: "internal" }), { status: 500 });
    start();
    expect(await screen.findByText("Could not look for the projects you already work in.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Try again" })).toBeInTheDocument();
  });

  it("offers nothing found once the list holds a project", async () => {
    start();
    await screen.findByText("harbor");
    expect(screen.queryByTestId("found-projects")).not.toBeInTheDocument();
  });

  it("removes a missing project from the list", async () => {
    start();
    await userEvent.click(await screen.findByRole("button", { name: "Remove from the list" }));
    await waitFor(() => { expect(posts).toContainEqual({ url: "/api/projects/remove", body: { projectId: "p3" } }); });
  });
});
