import type { WorktreeChange, WorktreeSettings } from "@contracts/plans";
import type { ProjectsResponse } from "@contracts/projects";
import { RUN_ROLES, RUN_STATES } from "@contracts/runs";
import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { type StubRequest, stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { WorktreesSection } from "./WorktreesSection";

const PROJECTS: ProjectsResponse = { listPath: "/list", projects: [{ id: "p1", name: "harbor", path: "/work/harbor", state: "ready" }] };
const RUNS = { runs: [{ id: "export-notes", role: RUN_ROLES.shift, archive: null, state: RUN_STATES.armed, title: "Export notes" }] };

describe("what happens to merged Builder worktrees, in Settings", () => {
  afterEach(() => vi.unstubAllGlobals());

  it("is turned off for a project or for one shift, and a shift's own choice is handed back", async () => {
    const held = { project: { value: true, source: "built-in" }, run: { value: true, source: "built-in" } } as Record<"project" | "run", WorktreeSettings["autoRemoveMerged"]>;
    const changes: StubRequest[] = [];
    stubFetch((request) => {
      if (request.url === "/api/projects") return Response.json(PROJECTS);
      if (request.url.endsWith("/runs")) return Response.json(RUNS);
      const whose = request.url.includes("run=export-notes") ? "run" : "project";
      if (request.method === "POST") {
        changes.push(request);
        const { autoRemoveMerged: value } = request.body as WorktreeChange;
        if (value === null) held[whose] = held.project;
        else held[whose] = { value, source: whose === "run" ? "run" : "rules" };
      }
      return Response.json({ autoRemoveMerged: held[whose] });
    });
    renderWithProviders(<WorktreesSection />);
    await waitFor(() => { expect(screen.getAllByRole("switch", { name: "Automatically remove merged Builder worktrees" })).toHaveLength(2); });
    const rows = () => screen.getAllByTestId("worktree-rows");
    const rowOf = (scope: string) => within(rows().find((row) => row.dataset.scope === scope) ?? document.body);
    expect(rowOf("project").getByRole("switch")).toBeChecked();

    fireEvent.click(rowOf("export-notes").getByRole("switch"));
    await waitFor(() => { expect(rowOf("export-notes").getByRole("switch")).not.toBeChecked(); });
    expect(changes[0]).toMatchObject({ url: "/api/projects/p1/worktrees?run=export-notes", body: { autoRemoveMerged: false } });
    expect(rowOf("project").getByRole("switch")).toBeChecked();
    expect(rowOf("export-notes").getByText(/Set for this shift only\./)).toBeInTheDocument();

    fireEvent.click(rowOf("export-notes").getByRole("button", { name: "Use the project's setting" }));
    await waitFor(() => { expect(rowOf("export-notes").getByRole("switch")).toBeChecked(); });
    expect(changes[1]).toMatchObject({ body: { autoRemoveMerged: null } });

    fireEvent.click(rowOf("project").getByRole("switch"));
    await waitFor(() => { expect(rowOf("project").getByRole("switch")).not.toBeChecked(); });
    expect(changes[2]).toMatchObject({ url: "/api/projects/p1/worktrees", body: { autoRemoveMerged: false } });
  });
});
