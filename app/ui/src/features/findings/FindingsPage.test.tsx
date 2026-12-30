import type { OpenFinding } from "@contracts/findings";
import { API_PATHS } from "@contracts/api";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router";
import { afterEach, describe, expect, it, vi } from "vitest";
import { stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { FindingActions } from "./FindingActions";
import { FindingsPage } from "./FindingsPage";

const PROJECTS = { listPath: "", projects: ["harbor", "quarry", "tide"].map((id) => ({ id, name: id, path: `/work/${id}`, state: "ready" })) };
/** The same words found in two projects have the same id in each. */
const FOUND: OpenFinding = { id: "f1", title: "The pager skips a page", evidence: "", day: "2026-12-28", shift: "", shiftId: null, item: null, path: ".nightshift/inbox/snags/pager.md" };

describe("the findings of every project", () => {
  afterEach(() => vi.unstubAllGlobals());

  it("lists them together, names a project it cannot read, and closes the chosen in the project of each", async () => {
    const open = new Set(["harbor", "tide"]);
    const sent: string[] = [];
    stubFetch(({ url, method }) => {
      if (url === API_PATHS.projects) return Response.json(PROJECTS);
      const project = url.split("/")[3] ?? "";
      if (project === "quarry") return Response.json({ error: "unreadable" }, { status: 500 });
      if (method === "POST") {
        sent.push(url);
        open.delete(project);
      }
      return Response.json({ findings: open.has(project) ? [FOUND] : [] });
    });
    renderWithProviders(<MemoryRouter><FindingActions /><FindingsPage /></MemoryRouter>);
    const cards = await screen.findAllByTestId("finding-card");
    expect(cards.map((card) => card.textContent)).toEqual([expect.stringContaining("harbor"), expect.stringContaining("tide")]);
    expect(await screen.findByText(/could not be read: quarry/)).toBeVisible();
    await userEvent.click(screen.getByRole("checkbox", { name: "Choose all 2" }));
    await userEvent.click(within(screen.getByTestId("picked")).getByRole("button", { name: "Close" }));
    const dialog = within(await screen.findByTestId("close-finding"));
    await userEvent.type(dialog.getByRole("textbox"), "abc1234");
    await userEvent.click(dialog.getByRole("button", { name: "Close all 2" }));
    await waitFor(() => { expect(sent).toEqual(["harbor", "tide"].map((id) => `/api/projects/${id}/findings/f1/close`)); });
    await waitFor(() => { expect(screen.queryByTestId("finding-card")).toBeNull(); });
  });
});
