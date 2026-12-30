import type { ProjectHistory, UsageTotals } from "@contracts/history";
import { screen } from "@testing-library/react";
import { MemoryRouter } from "react-router";
import { afterEach, expect, it, vi } from "vitest";
import { stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { UsagePanel } from "./UsagePanel";

const TOTALS: UsageTotals = { workingSeconds: 60, pausedSeconds: null, pauses: [], input: 1, cacheWrite: null, cacheRead: null, output: 1, reasoning: null };
const shift = (id: string, title: string | null, filed: boolean) => ({ projectId: "p1", shift: id.split("~").at(-1) ?? id, id, title, filed, teammate: null, totals: TOTALS });
const HISTORY: ProjectHistory = {
  projectId: "p1", name: "harbor", indexPath: null, entries: [], summaries: [], condensed: null, subjects: [],
  usage: { total: TOTALS, byProject: [], byShift: [shift("2026-11-18~export", "Export notes to a folder", true), shift("tidy", null, false)], byModel: [], byTeammate: [], models: [], projects: [], teammates: [] },
};

afterEach(() => vi.unstubAllGlobals());

it("says that nothing was recorded in a view that has no figures, instead of an empty table", async () => {
  stubFetch((request) => (request.url.endsWith("/computer-use") ? Response.json({ error: "not-found" }, { status: 404 }) : Response.json(HISTORY)));
  renderWithProviders(<MemoryRouter initialEntries={["/projects/p1?tab=usage&by=models"]}><UsagePanel projectId="p1" /></MemoryRouter>);
  expect(await screen.findByText("No working time or tokens are recorded for this project yet.")).toBeInTheDocument();
  expect(screen.queryByRole("table")).toBeNull();
});

it("names a shift by its title and leads to its page, also once it is filed", async () => {
  stubFetch((request) => (request.url.endsWith("/computer-use") ? Response.json({ error: "not-found" }, { status: 404 }) : Response.json(HISTORY)));
  renderWithProviders(<MemoryRouter initialEntries={["/projects/p1?tab=usage&by=time"]}><UsagePanel projectId="p1" /></MemoryRouter>);
  expect(await screen.findByRole("link", { name: "Export notes to a folder" })).toHaveAttribute("href", `/projects/p1/shifts/${encodeURIComponent("2026-11-18~export")}`);
  expect(screen.getByRole("link", { name: "tidy" })).toHaveAttribute("href", "/projects/p1/shifts/tidy");
});

it("shows what went through the cache and what was reasoning, for the project and for each shift", async () => {
  const spent: UsageTotals = { ...TOTALS, input: 5, cacheWrite: 2_000, cacheRead: 40_000, output: 700, reasoning: 300 };
  const history: ProjectHistory = { ...HISTORY, usage: { ...HISTORY.usage, total: spent, byShift: [{ ...shift("tidy", null, false), totals: spent }] } };
  stubFetch((request) => (request.url.endsWith("/computer-use") ? Response.json({ error: "not-found" }, { status: 404 }) : Response.json(history)));
  renderWithProviders(<MemoryRouter initialEntries={["/projects/p1?tab=usage&by=time"]}><UsagePanel projectId="p1" /></MemoryRouter>);
  expect(await screen.findAllByText("42K")).toHaveLength(2);
  expect(screen.getByRole("cell", { name: "42K" })).toBeInTheDocument();
  expect(screen.getByRole("cell", { name: "300" })).toBeInTheDocument();
});
