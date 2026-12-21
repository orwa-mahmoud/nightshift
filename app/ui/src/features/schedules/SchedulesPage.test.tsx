import type { ProjectsResponse } from "@contracts/projects";
import type { ScheduleStart, ScheduleSummary, SchedulesResponse } from "@contracts/schedules";
import { ActionCatalog } from "@shared/catalog/catalog";
import { fireEvent, screen, waitFor, within } from "@testing-library/react";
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
  clean: null,
  host: null,
  model: null,
  effort: null,
  access: null,
  nextDue: "2026-12-07T03:00:00.000Z",
  running: false,
  file: `${overrides.id}.md`,
  fields: { every: null, time: "07:00", weekdays: ["mon", "thu"], monthday: null, date: null, timezone: null, prompt: "Tidy up.", plan: null, skill: null, context: null, overlap: "skip", missed: "run", limit: 30 },
  ...overrides,
});

const SCHEDULES: SchedulesResponse = {
  schedules: [
    summary({ id: "iqm2", name: "Tidy twice a week", host: "codex", model: "gpt-5.5" }),
    summary({ id: "ce8q", name: "Morning summary", scope: "person", projectPath: null, projectId: null, cadence: "daily", active: false, nextDue: null }),
  ],
  problems: [],
  runsOnlyWhileAppIsOpen: true,
};

const PROJECTS: ProjectsResponse = {
  listPath: "/home/projects.md",
  projects: [{ id: "p1", name: "harbor", path: "/work/harbor", state: "ready" }],
};

const STARTS: ScheduleStart[] = [
  { id: "r1", started: "2026-12-04T03:00:00Z", ended: "2026-12-04T03:00:00Z", outcome: "missed", tokens: null, session: null, shift: null },
  { id: "r2", started: "2026-12-05T03:00:00Z", ended: "2026-12-05T03:20:00Z", outcome: "done", tokens: 1200, session: null, shift: "tidy-logs" },
];

let posts: { url: string; body: unknown }[];

const json = (body: unknown) => new Response(JSON.stringify(body), { status: 200 });

const start = (entry = "/schedules") => {
  const catalog = new ActionCatalog();
  renderWithProviders(
    <MemoryRouter initialEntries={[entry]}>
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
        if (url === "/api/schedules/starts") return json({ starts: STARTS });
        posts.push({ url, body });
        return json({ schedules: SCHEDULES.schedules });
      }
      if (url === "/api/schedules/runs") return json({ runs: STARTS.toReversed().map((run) => ({ ...run, schedule: { id: "iqm2", name: "Tidy twice a week", scope: "project", projectId: "p1" } })), unread: [] });
      if (url === "/api/projects") return json(PROJECTS);
      if (url === "/api/projects/p1/plans") return json({ plans: [{ key: "k1", path: null, name: "inspection", contract: "", gates: [], items: [] }] });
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

  it("lists a schedule's starts newest first, a missed time as missed, and links a start to its shift", async () => {
    start();
    await userEvent.click(await screen.findByText("Tidy twice a week"));
    const outcomes = await screen.findAllByTestId("shift-outcome");
    expect(outcomes.map((badge) => badge.textContent)).toEqual(["Done", "Missed"]);
    expect(screen.getByRole("link", { name: "Shift tidy-logs" })).toHaveAttribute("href", "/projects/p1/shifts/tidy-logs");
  });

  it("lists every schedule's runs in a view of their own, and opens the schedule one was", async () => {
    start();
    await userEvent.click(await screen.findByRole("radio", { name: "Runs" }));
    expect((await screen.findAllByTestId("shift-outcome")).map((badge) => badge.textContent)).toEqual(["Done", "Missed"]);
    await userEvent.click(screen.getAllByRole("cell", { name: "Tidy twice a week" })[0] ?? document.body);
    expect(await screen.findByRole("button", { name: "Run now" })).toBeInTheDocument();
  });

  it("changes a schedule in the form it was made with, and takes off what was emptied", async () => {
    start();
    await userEvent.click(await screen.findByText("Tidy twice a week"));
    await userEvent.click(await screen.findByRole("button", { name: "Edit" }));
    expect(await screen.findByLabelText("Prompt")).toHaveValue("Tidy up.");
    await userEvent.click(screen.getByRole("button", { name: "More options" }));
    await userEvent.clear(await screen.findByLabelText("Model", { selector: "input" }));
    fireEvent.change(screen.getByLabelText("At"), { target: { value: "08:30" } });
    await userEvent.click(screen.getByRole("button", { name: "Save the changes" }));
    await waitFor(() => { expect(posts).toHaveLength(1); });
    expect(posts[0]).toMatchObject({ url: "/api/schedules/change", body: { target: { scope: "project", projectId: "p1" }, id: "iqm2", fields: { time: "08:30", weekdays: ["mon", "thu"], model: "", host: "codex", missed: "run", limit: 30 } } });
  });

  it("adds a schedule from the short form", async () => {
    start();
    await userEvent.click(await screen.findByRole("button", { name: "Add a schedule" }));
    await userEvent.type(await screen.findByLabelText(/^Name/), "Evening check");
    await userEvent.type(screen.getByLabelText("Prompt"), "Check the open decisions.");
    await userEvent.click(screen.getByRole("button", { name: "Add the schedule" }));
    await waitFor(() => { expect(posts).toEqual([
        { url: "/api/schedules", body: { target: { scope: "person" }, fields: { cadence: "daily", name: "Evening check", time: "09:00", prompt: "Check the open decisions.", access: "project" } } },
      ]); },
    );
  });

  it("offers to add the first schedule where the empty list says there is none", async () => {
    stubFetch(({ url }) => (url === "/api/projects" ? json(PROJECTS) : json({ ...SCHEDULES, schedules: [] })));
    start();
    const empty = (await screen.findByText("No schedules yet.")).parentElement;
    if (empty === null) throw new Error("the empty state is missing");
    await userEvent.click(within(empty).getByRole("button", { name: "Add a schedule" }));
    expect(await screen.findByLabelText(/^Name/)).toBeInTheDocument();
  });

  it("opens a new schedule set to start a plan when a plan's board sends the person here", async () => {
    start("/schedules?project=p1&plan=inspection");
    await userEvent.type(await screen.findByLabelText(/^Name/), "Weekly inspection");
    expect((await screen.findAllByDisplayValue("inspection")).length).toBeGreaterThan(0);
    await userEvent.click(screen.getByRole("button", { name: "Add the schedule" }));
    await waitFor(() => { expect(posts).toEqual([
        { url: "/api/schedules", body: { target: { scope: "project", projectId: "p1" }, fields: { cadence: "daily", name: "Weekly inspection", time: "09:00", plan: "inspection" } } },
      ]); },
    );
  });

  it("adds a cleanup for a project that applies, with no agent, prompt or plan", async () => {
    start();
    await userEvent.click(await screen.findByRole("button", { name: "Add a schedule" }));
    await userEvent.type(await screen.findByLabelText(/^Name/), "Nightly cleanup");
    await userEvent.click(screen.getByRole("combobox", { name: "Belongs to" }));
    await userEvent.click(await screen.findByRole("option", { name: "harbor" }));
    await userEvent.click(screen.getByText("Cleanup"));
    await userEvent.click(screen.getByText("Apply"));
    expect(screen.queryByLabelText("Prompt")).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "More options" }));
    expect(screen.queryByRole("textbox", { name: "Agent" })).toBeNull();
    expect(screen.queryByRole("textbox", { name: "Model" })).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Add the schedule" }));
    await waitFor(() => { expect(posts).toEqual([
        { url: "/api/schedules", body: { target: { scope: "project", projectId: "p1" }, fields: { cadence: "daily", name: "Nightly cleanup", time: "09:00", clean: "apply" } } },
      ]); },
    );
  });

  it("offers no cleanup for a schedule of the person's, and drops it when the project is taken away", async () => {
    start();
    await userEvent.click(await screen.findByRole("button", { name: "Add a schedule" }));
    expect(await screen.findByText("A prompt")).toBeInTheDocument();
    expect(screen.queryByText("Cleanup")).toBeNull();
    await userEvent.click(screen.getByRole("combobox", { name: "Belongs to" }));
    await userEvent.click(await screen.findByRole("option", { name: "harbor" }));
    await userEvent.click(screen.getByText("Cleanup"));
    await userEvent.click(screen.getByRole("combobox", { name: "Belongs to" }));
    await userEvent.click(await screen.findByRole("option", { name: "You, across projects" }));
    expect(screen.queryByText("Cleanup")).toBeNull();
    expect(screen.getByLabelText("Prompt")).toBeInTheDocument();
  });

  it("shows what each schedule does, and a cleanup's mode", async () => {
    stubFetch(({ url, method }) => {
      if (method === "POST") return json({ starts: [] });
      if (url === "/api/projects") return json(PROJECTS);
      return json({ ...SCHEDULES, schedules: [...SCHEDULES.schedules, summary({ id: "cl1", name: "Sweep", kind: "clean", clean: "preview" })] });
    });
    start();
    const sweep = (await screen.findByText("Sweep")).closest<HTMLElement>('[role="listitem"], tr');
    const tidy = screen.getByText("Tidy twice a week").closest<HTMLElement>('[role="listitem"], tr');
    if (sweep === null || tidy === null) throw new Error("rows missing");
    expect(within(sweep).getByText(/Cleanup, preview/)).toBeInTheDocument();
    expect(within(tidy).getByText(/A prompt/)).toBeInTheDocument();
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

  it("says in its dialog where a schedule belongs, what it does, when it runs next and on which agent", async () => {
    start();
    await userEvent.click(await screen.findByText("Tidy twice a week"));
    const facts = await screen.findByTestId("schedule-facts");
    expect(facts).toHaveTextContent("harbor");
    expect(facts).toHaveTextContent("Weekly");
    expect(facts).toHaveTextContent("codex · gpt-5.5");
    await userEvent.click(screen.getByRole("button", { name: "Close" }));
    await userEvent.click(await screen.findByText("Morning summary"));
    expect(await screen.findByTestId("schedule-facts")).toHaveTextContent("The schedule default");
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

  it("keeps the schedule open when Escape leaves the question about removing it", async () => {
    start();
    await userEvent.click(await screen.findByText("Tidy twice a week"));
    await userEvent.click(await screen.findByRole("button", { name: "Remove" }));
    await screen.findByRole("dialog", { name: /Remove Tidy twice a week/ });
    await userEvent.keyboard("{Escape}");
    await waitFor(() => { expect(screen.queryByRole("dialog", { name: /Remove Tidy twice a week/ })).toBeNull(); });
    expect(screen.getByRole("dialog", { name: "Tidy twice a week" })).toBeInTheDocument();
    expect(posts).toEqual([]);
    await userEvent.keyboard("{Escape}");
    await waitFor(() => { expect(screen.queryByRole("dialog")).toBeNull(); });
  });

  it("does not say another schedule was started after one was run now", async () => {
    start();
    await userEvent.click(await screen.findByText("Tidy twice a week"));
    await userEvent.click(await screen.findByRole("button", { name: "Run now" }));
    expect(await screen.findByRole("status")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Close" }));
    await userEvent.click(await screen.findByText("Morning summary"));
    const other = await screen.findByRole("dialog", { name: "Morning summary" });
    expect(within(other).queryByRole("status")).toBeNull();
  });

  it("gives the focus back to the button that opened the form, and starts the next one empty", async () => {
    start();
    const opener = await screen.findByRole("button", { name: "Add a schedule" });
    await userEvent.click(opener);
    await userEvent.type(await screen.findByLabelText(/^Name/), "Evening check");
    await userEvent.keyboard("{Escape}");
    await waitFor(() => { expect(screen.queryByRole("dialog")).toBeNull(); });
    await waitFor(() => { expect(opener).toHaveFocus(); });
    await userEvent.keyboard("{Enter}");
    expect(await screen.findByLabelText(/^Name/)).toHaveValue("");
  });

  it("keeps the form as it was filled when a schedule cannot be saved, and saves it on the next try", async () => {
    let refused = true;
    stubFetch(({ url, method, body }) => {
      if (method !== "POST") return url === "/api/projects" ? json(PROJECTS) : json(SCHEDULES);
      if (refused) return new Response(JSON.stringify({ error: "internal" }), { status: 500 });
      posts.push({ url, body });
      return json({ schedules: SCHEDULES.schedules });
    });
    start();
    await userEvent.click(await screen.findByRole("button", { name: "Add a schedule" }));
    await userEvent.type(await screen.findByLabelText(/^Name/), "Evening check");
    await userEvent.type(screen.getByLabelText("Prompt"), "Check the open decisions.");
    await userEvent.click(screen.getByRole("button", { name: "Add the schedule" }));
    const form = screen.getByRole("dialog");
    expect(await within(form).findByRole("alert")).toBeInTheDocument();
    expect(within(form).getByLabelText(/^Name/)).toHaveValue("Evening check");
    refused = false;
    await userEvent.click(within(form).getByRole("button", { name: "Add the schedule" }));
    await waitFor(() => { expect(posts).toHaveLength(1); });
    await waitFor(() => { expect(screen.queryByRole("dialog")).toBeNull(); });
  });

  it("resumes a paused schedule from its dialog", async () => {
    start();
    await userEvent.click(await screen.findByText("Morning summary"));
    await userEvent.click(await screen.findByRole("button", { name: "Resume" }));
    await waitFor(() => { expect(posts).toEqual([{ url: "/api/schedules/resume", body: { target: { scope: "person" }, id: "ce8q" } }]); });
  });
});
