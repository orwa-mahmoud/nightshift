import type { ProjectsResponse } from "@contracts/projects";
import type { ScheduleRunSummary, ScheduleSummary, SchedulesResponse } from "@contracts/schedules";
import { ActionCatalog } from "@shared/catalog/catalog";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { renderWithProviders } from "../../../test/render";
import { stubFetch } from "../../../test/fetch-stub";
import { SchedulesPage } from "./SchedulesPage";

const summary = (overrides: Partial<ScheduleSummary> & Pick<ScheduleSummary, "id" | "name">): ScheduleSummary => ({
  scope: "project",
  projectPath: "/work/harbor",
  projectId: "p1",
  active: true,
  cadence: "weekly",
  kind: "prompt",
  host: null,
  model: null,
  effort: null,
  nextDue: "2026-12-07T03:00:00.000Z",
  running: false,
  file: `${overrides.id}.md`,
  ...overrides,
});

const SCHEDULES: SchedulesResponse = {
  schedules: [
    summary({ id: "iqm2", name: "Tidy twice a week" }),
    summary({ id: "ce8q", name: "Morning summary", scope: "person", projectPath: null, projectId: null, cadence: "daily", active: false, nextDue: null }),
  ],
  problems: [],
  runsOnlyWhileAppIsOpen: true,
};

const PROJECTS: ProjectsResponse = {
  listPath: "/home/projects.md",
  projects: [{ id: "p1", name: "harbor", path: "/work/harbor", state: "ready" }],
};

const RUNS: ScheduleRunSummary[] = [
  { id: "r1", started: "2026-12-04T03:00:00Z", ended: "2026-12-04T03:00:00Z", outcome: "missed", tokens: null, session: null, shift: null },
  { id: "r2", started: "2026-12-05T03:00:00Z", ended: "2026-12-05T03:20:00Z", outcome: "done", tokens: 1200, session: null, shift: "tidy-logs" },
];

let posts: { url: string; body: unknown }[];

const json = (body: unknown) => new Response(JSON.stringify(body), { status: 200 });

const start = () => {
  const catalog = new ActionCatalog();
  renderWithProviders(
    <MemoryRouter>
      <SchedulesPage />
    </MemoryRouter>,
    { catalog },
  );
  return catalog;
};

describe("the schedules screen", () => {
  beforeEach(() => {
    posts = [];
    stubFetch(({ url, method, body }) => {
      if (method === "POST") {
        if (url === "/api/schedules/runs") return json({ runs: RUNS });
        posts.push({ url, body });
        return json({ schedules: SCHEDULES.schedules });
      }
      if (url === "/api/projects") return json(PROJECTS);
      return json(SCHEDULES);
    });
  });

  afterEach(() => vi.unstubAllGlobals());

  it("says schedules run only while the app runs, and shows each one where it belongs", async () => {
    start();
    expect(await screen.findByText(/Schedules run only while this app is running/)).toBeInTheDocument();
    const tidy = (await screen.findByText("Tidy twice a week")).closest<HTMLElement>('[role="listitem"], tr');
    const morning = screen.getByText("Morning summary").closest<HTMLElement>('[role="listitem"], tr');
    if (tidy === null || morning === null) throw new Error("rows missing");
    expect(within(tidy).getByText("harbor")).toBeInTheDocument();
    expect(within(morning).getByText("You, across projects")).toBeInTheDocument();
    expect(within(morning).getByText("When resumed")).toBeInTheDocument();
    expect(within(morning).getByTestId("schedule-state")).toHaveTextContent("Paused");
  });

  it("lists a schedule's runs newest first, a missed time as missed, and links a shift to its run", async () => {
    start();
    await userEvent.click(await screen.findByText("Tidy twice a week"));
    const outcomes = await screen.findAllByTestId("run-outcome");
    expect(outcomes.map((badge) => badge.textContent)).toEqual(["Done", "Missed"]);
    expect(screen.getByRole("link", { name: "Shift tidy-logs" })).toHaveAttribute("href", "/projects/p1/runs/tidy-logs");
  });

  it("adds a schedule from the short form", async () => {
    start();
    await userEvent.click(await screen.findByRole("button", { name: "Add a schedule" }));
    await userEvent.type(await screen.findByLabelText(/^Name/), "Evening check");
    await userEvent.type(screen.getByLabelText("Prompt"), "Check the open decisions.");
    await userEvent.click(screen.getByRole("button", { name: "Add the schedule" }));
    await waitFor(() => { expect(posts).toEqual([
        { url: "/api/schedules", body: { target: { scope: "person" }, fields: { cadence: "daily", name: "Evening check", time: "09:00", prompt: "Check the open decisions." } } },
      ]); },
    );
  });

  it("runs a schedule now by click, and holds an agent's new schedule for approval", async () => {
    const catalog = start();
    await userEvent.click(await screen.findByText("Tidy twice a week"));
    await userEvent.click(await screen.findByRole("button", { name: "Run now" }));
    await waitFor(() => { expect(posts).toEqual([{ url: "/api/schedules/run", body: { target: { scope: "project", projectId: "p1" }, id: "iqm2" } }]); });
    const receipt = await catalog.execute({ key: "schedule.add", args: { name: "From chat", cadence: "daily", time: "08:00", prompt: "Hello" }, idempotencyKey: "agent-add" });
    expect(receipt.status).toBe("awaiting-approval");
    expect(posts).toHaveLength(1);
  });

  it("pauses an active schedule, and removes one once the person confirms", async () => {
    start();
    await userEvent.click(await screen.findByText("Tidy twice a week"));
    await userEvent.click(await screen.findByRole("button", { name: "Pause" }));
    await waitFor(() => { expect(posts).toEqual([{ url: "/api/schedules/pause", body: { target: { scope: "project", projectId: "p1" }, id: "iqm2" } }]); });
    await userEvent.click(screen.getByRole("button", { name: "Remove" }));
    const confirm = await screen.findByRole("dialog", { name: /Remove Tidy twice a week/ });
    await userEvent.click(within(confirm).getByRole("button", { name: "Remove" }));
    await waitFor(() => { expect(posts[1]).toEqual({ url: "/api/schedules/remove", body: { target: { scope: "project", projectId: "p1" }, id: "iqm2" } }); });
  });

  it("resumes a paused schedule from its drawer", async () => {
    start();
    await userEvent.click(await screen.findByText("Morning summary"));
    await userEvent.click(await screen.findByRole("button", { name: "Resume" }));
    await waitFor(() => { expect(posts).toEqual([{ url: "/api/schedules/resume", body: { target: { scope: "person" }, id: "ce8q" } }]); });
  });
});
