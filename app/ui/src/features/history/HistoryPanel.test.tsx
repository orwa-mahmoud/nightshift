import type { DeliverySummary, ProjectHistory, UsageTotals } from "@contracts/history";
import { screen } from "@testing-library/react";
import { MemoryRouter } from "react-router";
import { afterEach, expect, it, vi } from "vitest";
import { stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { HistoryPanel } from "./HistoryPanel";

const TOTALS: UsageTotals = { workingSeconds: 60, pausedSeconds: null, pauses: [], input: 1, cacheWrite: null, cacheRead: null, output: 1, reasoning: null };
const HISTORY: ProjectHistory = {
  projectId: "p1", name: "harbor", indexPath: null, entries: [], summaries: [], condensed: null, subjects: [],
  usage: { total: TOTALS, byProject: [], byShift: [{ projectId: "p1", shift: "tidy", id: "tidy", title: "tidy", filed: false, teammate: null, totals: TOTALS }], byModel: [], byTeammate: [], models: [], projects: [], teammates: [] },
};
const LAMP: DeliverySummary = { folder: "lamp", path: ".nightshift/archive/history/shifts/lamp.md", title: "Fix the lamp", usage: null, records: "lamp~lamp", completed: 1, covered: 1, missing: [], items: [] };

afterEach(() => vi.unstubAllGlobals());

it("when nothing is summarized, names Summarize history in the Archive and leads there", async () => {
  stubFetch(() => Response.json(HISTORY));
  renderWithProviders(<MemoryRouter initialEntries={["/projects/p1?tab=history"]}><HistoryPanel projectId="p1" /></MemoryRouter>);
  expect(await screen.findByText('In the Archive, open ⋯ (More actions) and choose "Summarize history" to see what was built and decided.')).toBeInTheDocument();
  expect(screen.getByRole("link", { name: "Open the Archive" })).toHaveAttribute("href", "/projects/p1?tab=archive");
  expect(screen.queryByRole("radio", { name: "By shift" })).toBeNull();
  expect(screen.queryByRole("link", { name: "tidy" })).toBeNull();
});

it("keeps the summaries and offers no delete of the original records", async () => {
  stubFetch(() => Response.json({ ...HISTORY, summaries: [LAMP], condensed: "history" }));
  renderWithProviders(<MemoryRouter initialEntries={["/projects/p1?tab=history"]}><HistoryPanel projectId="p1" /></MemoryRouter>);
  expect(await screen.findByTestId("delivery-summary")).toHaveTextContent("Fix the lamp");
  expect(screen.queryByRole("button", { name: "Delete original records" })).toBeNull();
});
