import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import { leftToRight } from "@core/direction";
import { PROJECTS_LIST_PATH } from "@shared/project-tabs";
import { createMemoryRouter, RouterProvider } from "react-router";
import { afterEach, describe, expect, it, vi } from "vitest";
import { stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { ProjectAddress } from "./ProjectAddress";
import { ProjectPage } from "./ProjectPage";

describe("a project an earlier version set up", () => {
  afterEach(() => vi.unstubAllGlobals());

  it("says what migrating it changes before it migrates, and names a shift at work", async () => {
    const asked: string[] = [];
    const project = { id: "p1", name: "Harbor", path: "/work/harbor", state: "older" };
    const sent: unknown[] = [];
    let atWork = ["night"];
    stubFetch(({ url, method, body }) => {
      asked.push(url);
      if (method !== "POST") return Response.json({ listPath: "/l", projects: [project] });
      sent.push(body);
      return Response.json({ done: false, able: atWork.length === 0, atWork, moves: 12, settings: 0, links: 3, decisions: 0, said: "  move  a -> b", project });
    });
    const router = createMemoryRouter([{ path: "/projects/:projectId", element: <ProjectPage /> }], { initialEntries: ["/projects/p1"] });
    renderWithProviders(<RouterProvider router={router} />);
    fireEvent.click(within(await screen.findByTestId("older-project")).getByRole("button", { name: "Migrate" }));
    const dialog = await screen.findByRole("dialog");
    expect(await within(dialog).findByTestId("migrate-at-work")).toHaveTextContent(`The shift ${leftToRight("night")} is at work.`);
    expect(within(dialog).getByRole("button", { name: "Migrate" })).toBeDisabled();
    atWork = [];
    fireEvent.click(within(dialog).getByRole("button", { name: "Check again" }));
    expect(await within(dialog).findByText("Records that move to their new places: 12")).toBeInTheDocument();
    expect(within(dialog).queryByText(/Settings that take/)).toBeNull();
    expect(sent).toEqual([{ projectId: "p1", apply: false }, { projectId: "p1", apply: false }]);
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

describe("a project that is removed from its own page", () => {
  afterEach(() => vi.unstubAllGlobals());

  it("leads back to the list, with what was done", async () => {
    stubFetch(({ url, method }) => {
      if (method === "POST") return new Response(null, { status: 204 });
      if (url.endsWith("/removal")) return Response.json({ records: null, whyNot: "not-set-up", usedBy: [], folders: [], shared: false, counts: { shifts: 0, archived: 0, plans: 0, drafts: 0, decisions: 0, receipts: 0 }, atWork: [], unsaved: [], kept: [] });
      return Response.json({ listPath: "/l", projects: [{ id: "p1", name: "Harbor", path: "/work/harbor", state: "not-set-up" }] });
    });
    const router = createMemoryRouter([{ path: "/projects/:projectId", element: <ProjectPage /> }, { path: PROJECTS_LIST_PATH, element: <p>The list</p> }], { initialEntries: ["/projects/p1"] });
    renderWithProviders(<RouterProvider router={router} />);
    fireEvent.click(await screen.findByRole("button", { name: "Remove project…" }));
    fireEvent.click(within(await screen.findByRole("dialog")).getByRole("button", { name: "Take it off the list" }));
    expect(await screen.findByText("The list")).toBeInTheDocument();
    expect(router.state.location.state).toEqual({ removed: { name: "Harbor", deleted: null } });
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
    expect(await screen.findByRole("dialog", { name: "Where Harbor keeps its records" })).toBeInTheDocument();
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
