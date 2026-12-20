import { screen } from "@testing-library/react";
import { createMemoryRouter, RouterProvider } from "react-router";
import { afterEach, describe, expect, it, vi } from "vitest";
import { stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { ProjectPage } from "./ProjectPage";

describe("a project an earlier version set up", () => {
  afterEach(() => vi.unstubAllGlobals());

  it("shows the command that migrates it and asks for nothing of its records", async () => {
    const asked: string[] = [];
    stubFetch(({ url }) => {
      asked.push(url);
      return Response.json({ listPath: "/l", projects: [{ id: "p1", name: "Harbor", path: "/work/harbor", state: "older" }] });
    });
    const router = createMemoryRouter([{ path: "/projects/:projectId", element: <ProjectPage /> }], { initialEntries: ["/projects/p1"] });
    renderWithProviders(<RouterProvider router={router} />);
    expect(await screen.findByTestId("older-project")).toHaveTextContent("ns migrate-state --apply");
    expect(screen.getByText("Harbor")).toBeInTheDocument();
    expect(asked.filter((url) => url.startsWith("/api/projects/p1"))).toEqual([]);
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
