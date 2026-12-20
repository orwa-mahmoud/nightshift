import type { AskOwnerSettings } from "@contracts/plans";
import type { ProjectsResponse } from "@contracts/projects";
import { AGENT_ROLES, SHIFT_STATES } from "@contracts/shifts";
import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { type StubRequest, stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { AskOwnerSection } from "./AskOwnerSection";

const PROJECTS: ProjectsResponse = { listPath: "/list", projects: [{ id: "p1", name: "harbor", path: "/work/harbor", state: "ready" }] };
const SHIFTS = { shifts: [
  { id: "export-notes", role: AGENT_ROLES.coordinator, archive: null, state: SHIFT_STATES.armed, title: "Export notes" },
  { id: "old-shift", role: AGENT_ROLES.coordinator, archive: "2026-11-18", state: SHIFT_STATES.ended, title: "Filed" },
] };

describe("how a shift asks, in Settings", () => {
  afterEach(() => vi.unstubAllGlobals());

  it("shows the project's settings and each live shift's, and changes each where it belongs", async () => {
    const project: AskOwnerSettings = { mode: { value: "default", source: "built-in" }, waitMinutes: { value: 10, source: "built-in" }, onTimeout: { value: "default", source: "built-in" } };
    let shift: AskOwnerSettings = { ...project, onTimeout: { value: "wait", source: "shift" } };
    const changes: StubRequest[] = [];
    stubFetch((request) => {
      if (request.url === "/api/projects") return Response.json(PROJECTS);
      if (request.url.endsWith("/shifts")) return Response.json(SHIFTS);
      const forShift = request.url.includes("shift=export-notes");
      if (request.method === "POST") {
        changes.push(request);
        const body = request.body as { mode?: "ask"; unset?: string[] };
        if (forShift && body.unset?.includes("onTimeout") === true) shift = { ...shift, onTimeout: { value: "default", source: "built-in" } };
        if (!forShift && body.mode === "ask") return Response.json({ ...project, mode: { value: "ask", source: "rules" } });
      }
      return Response.json(forShift ? shift : project);
    });
    renderWithProviders(<AskOwnerSection />);
    await waitFor(() => { expect(screen.getAllByTestId("ask-owner-rows")).toHaveLength(2); });
    const [forProject, forShift] = screen.getAllByTestId("ask-owner-rows");
    expect(forShift).toHaveAttribute("data-scope", "export-notes");
    expect(screen.getByText("Shift: Export notes")).toBeInTheDocument();
    expect(screen.queryByText("Shift: Filed")).toBeNull();

    fireEvent.click(within(forProject ?? document.body).getByRole("radio", { name: "Ask me right away" }));
    await waitFor(() => { expect(changes).toHaveLength(1); });
    expect(changes[0]).toMatchObject({ url: "/api/projects/p1/ask-owner", body: { mode: "ask" } });

    // The shift's own answer can be handed back, so the project's answers for it again.
    expect(within(forShift ?? document.body).getByText(/Set for this shift only\./)).toBeInTheDocument();
    fireEvent.click(within(forShift ?? document.body).getByRole("button", { name: "Use the project's setting" }));
    await waitFor(() => { expect(changes).toHaveLength(2); });
    expect(changes[1]).toMatchObject({ url: "/api/projects/p1/ask-owner?shift=export-notes", body: { unset: ["onTimeout"] } });
    await waitFor(() => { expect(within(forShift ?? document.body).queryByRole("button", { name: "Use the project's setting" })).toBeNull(); });
  });
});
