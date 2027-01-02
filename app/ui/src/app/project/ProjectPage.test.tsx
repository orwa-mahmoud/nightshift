import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { PROJECT_PATHS } from "@contracts/projects";
import { leftToRight } from "@core/direction";
import { PROJECTS_LIST_PATH } from "@shared/project-tabs";
import { useProjects } from "@shared/projects/use-projects";
import { createMemoryRouter, RouterProvider } from "react-router";
import { afterEach, describe, expect, it, vi } from "vitest";
import { stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { emptyShift } from "../../../test/shift";
import { ProjectAddress } from "./ProjectAddress";
import { ProjectPage } from "./ProjectPage";

describe("a project an earlier version set up", () => {
  afterEach(() => vi.unstubAllGlobals());

  it("says what migrating it changes before it migrates, and names a shift at work", async () => {
    const asked: string[] = [];
    const project = { id: "p1", name: "Harbor", path: "/work/harbor", state: "older" };
    const sent: unknown[] = [];
    let atWork = [{ shift: "night", stopping: false }];
    stubFetch(({ url, method, body }) => {
      if (url === PROJECT_PATHS.stopToMigrate) atWork = [{ shift: "night", stopping: true }];
      asked.push(url);
      if (method !== "POST") return Response.json({ listPath: "/l", projects: [project] });
      sent.push(body);
      return Response.json({ done: false, able: atWork.length === 0, atWork, moves: 12, lists: 0, contracts: 0, settings: 0, links: 3, decisions: 0, snags: 0, copies: [], said: "  move  a -> b", project });
    });
    const router = createMemoryRouter([{ path: "/projects/:projectId", element: <ProjectPage /> }], { initialEntries: ["/projects/p1"] });
    renderWithProviders(<RouterProvider router={router} />);
    fireEvent.click(within(await screen.findByTestId("older-project")).getByRole("button", { name: "Migrate" }));
    const dialog = await screen.findByRole("dialog");
    expect(await within(dialog).findByTestId("migrate-at-work")).toHaveTextContent(`The shift ${leftToRight("night")} is at work.`);
    expect(within(dialog).getByRole("button", { name: "Migrate" })).toBeDisabled();
    fireEvent.click(within(dialog).getByRole("button", { name: "Stop the shift" }));
    const question = await screen.findByRole("dialog", { name: /Stop the shift .*night/u });
    fireEvent.click(within(question).getByRole("button", { name: "Stop the shift" }));
    await waitFor(() => { expect(within(dialog).getByTestId("migrate-at-work")).toHaveTextContent("is stopping"); });
    expect(within(dialog).getByRole("button", { name: "Migrate" })).toBeDisabled();
    // The agent leaves, and the window sees it without a click.
    atWork = [];
    expect(await within(dialog).findByText("Records that move to their new places: 12", {}, { timeout: 5000 })).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Migrate" })).toBeEnabled();
    expect(within(dialog).queryByText(/Settings that take/)).toBeNull();
    expect(sent).toEqual([{ projectId: "p1", apply: false }, { projectId: "p1", shift: "night" }, { projectId: "p1", apply: false }]);
    expect(asked.filter((url) => url.startsWith("/api/projects/p1"))).toEqual([]);
  });
});

describe("an address that names a project by another of its folders", () => {
  afterEach(() => vi.unstubAllGlobals());

  it("leads to the same page of the project itself", async () => {
    stubFetch(() => Response.json({ listPath: "/l", projects: [{ id: "p1", otherIds: ["p2"], name: "Harbor", path: "/work/harbor", state: "ready" }] }));
    const pages = [{ path: "/projects/:projectId/plans/:planKey", element: <p>The plan</p> }];
    const router = createMemoryRouter([{ element: <ProjectAddress />, children: pages }], { initialEntries: ["/projects/p2/plans/tidy?item=3"] });
    renderWithProviders(<RouterProvider router={router} />);
    await waitFor(() => { expect(router.state.location).toMatchObject({ pathname: "/projects/p1/plans/tidy", search: "?item=3" }); });
    expect(await screen.findByText("The plan")).toBeInTheDocument();
  });
});

describe("a project whose folder goes while one of its pages is open", () => {
  afterEach(() => vi.unstubAllGlobals());

  it("says so in the page's place, and the page is back with the folder", async () => {
    let state = "ready";
    stubFetch(() => Response.json({ listPath: "/l", projects: [{ id: "p1", name: "Harbor", path: "/work/harbor", state }] }));
    const ReadAgain = () => {
      const projects = useProjects();
      return <button type="button" onClick={() => void projects.refetch()}>Read again</button>;
    };
    const pages = [{ path: "/projects/:projectId/shifts/:shiftId", element: <p>The shift</p> }];
    const router = createMemoryRouter([{ element: <><ReadAgain /><ProjectAddress /></>, children: pages }], { initialEntries: ["/projects/p1/shifts/night?section=log"] });
    renderWithProviders(<RouterProvider router={router} />);
    expect(await screen.findByText("The shift")).toBeInTheDocument();

    state = "missing";
    fireEvent.click(screen.getByRole("button", { name: "Read again" }));
    const gone = await screen.findByTestId("project-gone");
    expect(gone).toHaveTextContent("/work/harbor");
    expect(within(gone).getByRole("link")).toHaveAttribute("href", PROJECTS_LIST_PATH);
    expect(screen.queryByText("The shift")).toBeNull();

    state = "ready";
    fireEvent.click(screen.getByRole("button", { name: "Read again" }));
    expect(await screen.findByText("The shift")).toBeInTheDocument();
    expect(router.state.location).toMatchObject({ pathname: "/projects/p1/shifts/night", search: "?section=log" });
  });
});

describe("the actions of a project's tabs", () => {
  afterEach(() => vi.unstubAllGlobals());

  it("are those of the open tab alone, and what is done to the project itself is in none", async () => {
    stubFetch(({ url }) => {
      if (url === "/api/projects") return Response.json({ listPath: "/l", projects: [{ id: "p1", name: "Harbor", path: "/work/harbor", state: "ready" }] });
      return Response.json({ error: "internal" }, { status: 500 });
    });
    const router = createMemoryRouter([{ path: "/projects/:projectId", element: <ProjectPage /> }], { initialEntries: ["/projects/p1?tab=plans"] });
    renderWithProviders(<RouterProvider router={router} />);
    const offered = () => ["Plan with an agent", "Run a plan with an agent", "Review a shift with an agent", "Remove project…"].filter((name) => screen.queryByRole("button", { name }) !== null);
    await waitFor(() => { expect(offered()).toEqual(["Plan with an agent", "Run a plan with an agent"]); });
    await act(() => router.navigate("/projects/p1?tab=shifts"));
    await waitFor(() => { expect(offered()).toEqual(["Review a shift with an agent"]); });
    await act(() => router.navigate("/projects/p1?tab=findings"));
    await waitFor(() => { expect(offered()).toEqual([]); });
  });
});

describe("going straight from one project to another", () => {
  afterEach(() => vi.unstubAllGlobals());

  it("leaves what was ticked in the first behind, where a shift of the same name waits in the second", async () => {
    stubFetch(({ url }) => {
      if (url === "/api/projects") return Response.json({ listPath: "/l", projects: ["p1", "p2"].map((id) => ({ id, name: id, path: `/work/${id}`, state: "ready" })) });
      const listed = /^\/api\/projects\/(p\d)\/shifts$/.exec(url);
      if (listed !== null) return Response.json({ projectId: listed[1], shifts: [emptyShift("2026-12-24", { title: `The night of ${listed[1] ?? ""}`, ticked: 1 })] });
      return Response.json({ error: "internal" }, { status: 500 });
    });
    const router = createMemoryRouter([{ path: "/projects/:projectId", element: <ProjectPage /> }], { initialEntries: ["/projects/p1"] });
    renderWithProviders(<RouterProvider router={router} />);
    fireEvent.click(await screen.findByRole("checkbox", { name: /The night of p1/ }));
    expect(screen.getByRole("checkbox", { name: /The night of p1/ })).toBeChecked();
    await act(() => router.navigate("/projects/p2"));
    expect(await screen.findByRole("checkbox", { name: /The night of p2/ })).not.toBeChecked();
  });
});

describe("a project that is not set up", () => {
  afterEach(() => vi.unstubAllGlobals());

  it("leads to its setup and asks for nothing of its records", async () => {
    const asked: string[] = [];
    stubFetch(({ url }) => {
      asked.push(url);
      return Response.json({ listPath: "/l", projects: [{ id: "p1", name: "Harbor", path: "/work/harbor", state: "not-set-up" }] });
    });
    const router = createMemoryRouter([{ path: "/projects/:projectId", element: <ProjectPage /> }], { initialEntries: ["/projects/p1"] });
    renderWithProviders(<RouterProvider router={router} />);
    expect(await screen.findByRole("link", { name: "Set it up" })).toHaveAttribute("href", "/?setup=p1");
    expect(asked.filter((url) => url.startsWith("/api/projects/p1"))).toEqual([]);
  });
});

describe("a project whose records folder is not there", () => {
  afterEach(() => vi.unstubAllGlobals());

  it("says which folder that is and what puts it right, and asks for nothing of its records", async () => {
    const asked: string[] = [];
    const records = { folder: "/drive/harbor", name: "/drive/harbor", chosenBy: "list", other: null, before: [], trouble: { kind: "gone", said: "", command: "", left: null } };
    stubFetch(({ url }) => {
      asked.push(url);
      return Response.json({ listPath: "/l", projects: [{ id: "p1", name: "Harbor", path: "/work/harbor", records, state: "records-gone" }] });
    });
    const router = createMemoryRouter([{ path: "/projects/:projectId", element: <ProjectPage /> }], { initialEntries: ["/projects/p1"] });
    renderWithProviders(<RouterProvider router={router} />);
    const trouble = await screen.findByTestId("records-trouble");
    expect(trouble).toHaveTextContent("/drive/harbor");
    expect(within(trouble).getByRole("link", { name: "Set that folder up" })).toHaveAttribute("href", "/?setup=p1");
    fireEvent.click(within(trouble).getByRole("button", { name: "Choose a folder" }));
    expect(await screen.findByRole("dialog", { name: "Storage location of Harbor" })).toBeInTheDocument();
    expect(asked.filter((url) => url.startsWith("/api/projects/p1"))).toEqual([]);
  });
});

describe("an address of a project that is not there", () => {
  afterEach(() => vi.unstubAllGlobals());

  it("leads back to the projects", async () => {
    stubFetch(() => Response.json({ listPath: "/l", projects: [] }));
    const router = createMemoryRouter(
      [
        { path: "/projects/:projectId", element: <ProjectPage /> },
        { path: PROJECTS_LIST_PATH, element: <p>The list</p> },
      ],
      { initialEntries: ["/projects/gone"] },
    );
    renderWithProviders(<RouterProvider router={router} />);
    fireEvent.click(await screen.findByRole("button", { name: "Back to projects" }));
    expect(await screen.findByText("The list")).toBeInTheDocument();
  });
});
