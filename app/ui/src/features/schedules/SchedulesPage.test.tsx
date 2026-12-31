import type { ProjectsResponse } from "@contracts/projects";
import type { ScheduleStart, ScheduleSummary, SchedulesResponse } from "@contracts/schedules";
import type { SkillsResponse } from "@contracts/skills";
import { ActionCatalog } from "@shared/catalog/catalog";
import { clickCall } from "@shared/catalog/context";
import { useChatPanel } from "@shared/chat/panel";
import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { ReactNode } from "react";
import { MemoryRouter } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { agentOf, connectionOf, modelOf, overviewOf } from "../../../test/agents";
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
  nextDue: "2026-12-07T03:00:00.000Z", created: "2026-12-01T06:00:00Z", updated: null,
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
  projects: [
    { id: "p1", name: "harbor", path: "/work/harbor", records: ".nightshift", state: "ready" },
    { id: "p2", name: "orchard", path: "/work/orchard", records: ".nightshift", state: "ready" },
  ],
};

const SKILLS: SkillsResponse = {
  sources: [
    { id: "personal", name: "", kind: "personal", path: "/home/skills", state: "ready", problem: null },
    { id: "team", name: "Team", kind: "library", path: "/work/skills", state: "ready", problem: null },
  ],
  skills: [
    { source: "personal", key: "weekly-report", description: "Mine", folder: "/home/skills/weekly-report", origin: null },
    { source: "team", key: "weekly-report", description: "Theirs", folder: "/work/skills/weekly-report", origin: null },
  ],
  problems: [],
};

const CODEX = agentOf("codex", [], { connections: [connectionOf("sign-in", { models: [modelOf("gpt-5.5", { efforts: ["low", "high"] }), modelOf("gpt-5.5-mini", { efforts: ["low"] })] })] });
const CLAUDE = agentOf("claude", ["opus"]);

const STARTS: ScheduleStart[] = [
  { id: "r1", started: "2026-12-04T03:00:00Z", ended: "2026-12-04T03:00:00Z", outcome: "missed", tokens: null, session: null, shift: null },
  { id: "r2", started: "2026-12-05T03:00:00Z", ended: "2026-12-05T03:20:00Z", outcome: "done", tokens: 1200, session: null, shift: "tidy-logs" },
];

let posts: { url: string; body: unknown }[];

const json = (body: unknown) => new Response(JSON.stringify(body), { status: 200 });

/** What the screen reads besides what a test is about. */
const readOf = (url: string, schedules: SchedulesResponse = SCHEDULES) => {
  if (url === "/api/projects") return json(PROJECTS);
  if (url === "/api/projects/p1/plans") return json({ plans: [{ key: "k1", path: null, name: "inspection", contract: "", gates: [], items: [] }] });
  if (url === "/api/projects/p2/plans") return json({ plans: [] });
  if (url === "/api/agents") return json(overviewOf(["codex", "claude"]));
  if (url === "/api/agents/codex") return json(CODEX);
  if (url === "/api/agents/claude") return json(CLAUDE);
  if (url === "/api/skills") return json(SKILLS);
  if (url === "/api/settings") return json({});
  return json(schedules);
};

const pick = async (field: string | RegExp, option: string | RegExp) => {
  await userEvent.click(await screen.findByRole("combobox", { name: field }));
  await userEvent.click(await screen.findByRole("option", { name: option }));
};

/** Says which conversation the screen has opened. */
const OpenConversation = () => {
  const { opened, chats } = useChatPanel();
  return opened ? <p>open: {chats.at(-1)?.sessionId}</p> : null;
};

const start = (entry = "/schedules", beside: ReactNode = null) => {
  const catalog = new ActionCatalog();
  renderWithProviders(
    <MemoryRouter initialEntries={[entry]}>
      <SchedulesPage />
      {beside}
    </MemoryRouter>,
    { catalog },
  );
  return catalog;
};

const openForm = async () => {
  start();
  await userEvent.click(await screen.findByRole("button", { name: "Add a schedule" }));
  await screen.findByLabelText(/^Name/);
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
      return readOf(url);
    });
  });

  afterEach(() => vi.unstubAllGlobals());

  it("says schedules run only while the app runs, and shows each one where it belongs", async () => {
    start();
    await userEvent.hover(await screen.findByRole("button", { name: "About this page" }));
    expect(await screen.findByRole("tooltip")).toHaveTextContent(/Schedules run only while this app is running/);
    const tidy = (await screen.findByText("Tidy twice a week")).closest<HTMLElement>('[role="listitem"], tr');
    const morning = screen.getByText("Morning summary").closest<HTMLElement>('[role="listitem"], tr');
    if (tidy === null || morning === null) throw new Error("rows missing");
    expect(within(tidy).getByText("harbor")).toBeInTheDocument();
    expect(within(morning).getByText("You, across projects")).toBeInTheDocument();
    expect(within(morning).getByText("When resumed")).toBeInTheDocument();
    expect(within(morning).getByTestId("schedule-state")).toHaveTextContent("Paused");
  });

  it("names the zone of a time kept on another clock than the reader's, beside the next start on their own", async () => {
    const kept = summary({ id: "iqm2", name: "Tidy twice a week" });
    stubFetch(({ url }) => (url.endsWith("/schedules") ? Response.json({ ...SCHEDULES, schedules: [{ ...kept, fields: { ...kept.fields, timezone: "Pacific/Apia" } }] }) : Response.json({ projects: [], listPath: "" })));
    renderWithProviders(<MemoryRouter><SchedulesPage /></MemoryRouter>);
    expect(await screen.findByText(/^Weekly on Mon and Thu/)).toHaveTextContent("Pacific/Apia");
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

  it("sends what was changed in the form with what belongs to it, and leaves the rest as another window may have set it", async () => {
    start();
    await userEvent.click(await screen.findByText("Tidy twice a week"));
    await userEvent.click(await screen.findByRole("button", { name: "Edit" }));
    expect(await screen.findByLabelText(/^Prompt/)).toHaveValue("Tidy up.");
    await userEvent.click(screen.getByRole("button", { name: "More options" }));
    // The model it has is picked again, which takes it off.
    await pick("Model", "gpt-5.5");
    fireEvent.change(screen.getByLabelText("At"), { target: { value: "08:30" } });
    await userEvent.click(screen.getByRole("button", { name: "Save the changes" }));
    await waitFor(() => { expect(posts).toHaveLength(1); });
    expect(posts[0]).toEqual({ url: "/api/schedules/change", body: { target: { scope: "project", projectId: "p1" }, id: "iqm2", fields: { cadence: "weekly", time: "08:30", timezone: "", weekdays: ["mon", "thu"], host: "codex", model: "", effort: "" } } });
  });

  it("adds a schedule from the short form", async () => {
    start();
    await userEvent.click(await screen.findByRole("button", { name: "Add a schedule" }));
    await userEvent.type(await screen.findByLabelText(/^Name/), "Evening check");
    await userEvent.type(screen.getByLabelText(/^Prompt/), "Check the open decisions.");
    await userEvent.click(screen.getByRole("button", { name: "Add the schedule" }));
    await waitFor(() => { expect(posts).toEqual([
        { url: "/api/schedules", body: { target: { scope: "person" }, fields: { cadence: "daily", name: "Evening check", time: "09:00", prompt: "Check the open decisions.", access: "project", overlap: "skip", missed: "run" } } },
      ]); },
    );
  });

  it("picks the agent, then a model it lists, then an effort that model takes, and drops what no longer fits", async () => {
    await openForm();
    await userEvent.type(screen.getByLabelText(/^Name/), "Evening check");
    await userEvent.type(screen.getByLabelText(/^Prompt/), "Check the open decisions.");
    await userEvent.click(screen.getByRole("button", { name: "More options" }));
    expect(await screen.findByRole("combobox", { name: "Model" })).toBeDisabled();
    await pick("Agent", "codex");
    await pick("Model", "gpt-5.5");
    await pick("Effort", "high");
    await pick("Model", "gpt-5.5-mini");
    expect(screen.getByRole("combobox", { name: "Effort" })).toHaveValue("");
    await pick("Effort", "low");
    await pick("Agent", "claude");
    expect(screen.getByRole("combobox", { name: "Model" })).toHaveValue("");
    await pick("Model", "opus");
    await userEvent.click(screen.getByRole("button", { name: "Add the schedule" }));
    await waitFor(() => { expect(posts).toHaveLength(1); });
    const { fields } = posts[0]?.body as { fields: Record<string, unknown> };
    expect(fields).toMatchObject({ host: "claude", model: "opus" });
    expect(fields).not.toHaveProperty("effort");
  });

  it("finds a time zone by its city and offers a skill two sources share once, and saves both by their own names", async () => {
    await openForm();
    await userEvent.type(screen.getByLabelText(/^Name/), "Evening check");
    await userEvent.type(screen.getByLabelText(/^Prompt/), "Write the report.");
    await userEvent.click(screen.getByRole("button", { name: "More options" }));
    await pick("Skill", /^weekly-report/);
    await userEvent.type(await screen.findByRole("combobox", { name: "Time zone" }), "new york");
    await userEvent.click(await screen.findByRole("option", { name: "America/New York" }));
    await userEvent.click(screen.getByRole("button", { name: "Add the schedule" }));
    await waitFor(() => { expect(posts).toHaveLength(1); });
    expect(posts[0]).toMatchObject({ body: { fields: { skill: "weekly-report", timezone: "America/New_York" } } });
  });

  it("keeps a saved model its agent no longer lists, says so, and leaves it on the schedule", async () => {
    stubFetch(({ url, method, body }) => {
      if (method !== "POST") return readOf(url, { ...SCHEDULES, schedules: [summary({ id: "iqm2", name: "Tidy twice a week", host: "codex", model: "gpt-4" })] });
      if (url === "/api/schedules/starts") return json({ starts: [] });
      if (url === "/api/agents/codex/confirm-model") return json(CODEX);
      posts.push({ url, body });
      return json({ schedules: SCHEDULES.schedules });
    });
    start();
    await userEvent.click(await screen.findByText("Tidy twice a week"));
    await userEvent.click(await screen.findByRole("button", { name: "Edit" }));
    await userEvent.click(await screen.findByRole("button", { name: "More options" }));
    expect(await screen.findByRole("combobox", { name: "Model" })).toHaveValue("gpt-4");
    expect(await screen.findByTestId("model-flag")).toBeInTheDocument();
    await userEvent.type(screen.getByLabelText(/^Name/), " and tests");
    await userEvent.click(screen.getByRole("button", { name: "Save the changes" }));
    await waitFor(() => { expect(posts).toHaveLength(1); });
    expect(posts[0]).toMatchObject({ body: { fields: { name: "Tidy twice a week and tests" } } });
    expect((posts[0]?.body as { fields: object }).fields).not.toHaveProperty("model");
  });

  it("names every field that is missing or wrong, sends nothing, and keeps what was typed", async () => {
    await openForm();
    await pick("Repeats", "Once");
    fireEvent.change(screen.getByLabelText("On"), { target: { value: "2020-01-01" } });
    await userEvent.type(screen.getByLabelText(/^Prompt/), "Check the open decisions.");
    await userEvent.click(screen.getByRole("button", { name: "Add the schedule" }));
    const name = screen.getByLabelText(/^Name/);
    expect(name).toBeInvalid();
    expect(name).toHaveFocus();
    expect(screen.getByLabelText("On")).toBeInvalid();
    expect(screen.getByLabelText(/^Prompt/)).toHaveValue("Check the open decisions.");
    expect(posts).toEqual([]);
  });

  it("drops a plan when another project is chosen, and says where a project with none gets one", async () => {
    await openForm();
    await pick("Belongs to", "harbor");
    await userEvent.click(screen.getByText("A plan"));
    await pick(/^Plan/, "inspection");
    await pick("Belongs to", "orchard");
    expect(await screen.findByRole("link", { name: "Write a plan" })).toHaveAttribute("href", "/projects/p2?tab=plans");
    expect(screen.getByRole("combobox", { name: /^Plan/ })).toHaveValue("");
  });

  it("asks before a written prompt is lost, and keeps it when the person stays", async () => {
    await openForm();
    await userEvent.type(screen.getByLabelText(/^Prompt/), "Check the open decisions.");
    await userEvent.keyboard("{Escape}");
    const question = await screen.findByRole("dialog", { name: "Close without saving?" });
    await userEvent.click(within(question).getByRole("button", { name: "Cancel" }));
    expect(screen.getByLabelText(/^Prompt/)).toHaveValue("Check the open decisions.");
    await userEvent.keyboard("{Escape}");
    await userEvent.click(await screen.findByRole("button", { name: "Close without saving" }));
    await waitFor(() => { expect(screen.queryByRole("dialog")).toBeNull(); });
    expect(posts).toEqual([]);
  });

  it("offers to add the first schedule where the empty list says there is none", async () => {
    stubFetch(({ url }) => readOf(url, { ...SCHEDULES, schedules: [] }));
    start();
    const headline = await screen.findByRole("heading", { name: "Set it once, let it run" });
    const empty = headline.parentElement?.parentElement;
    if (empty === null || empty === undefined) throw new Error("the empty state is missing");
    await userEvent.click(within(empty).getByRole("button", { name: "Add a schedule" }));
    expect(await screen.findByLabelText(/^Name/)).toBeInTheDocument();
  });

  it("opens a new schedule set to start a plan when a plan's board sends the person here", async () => {
    start("/schedules?project=p1&plan=inspection");
    expect(await screen.findByLabelText(/^Name/)).toHaveValue("inspection");
    await userEvent.click(screen.getByRole("button", { name: "Add the schedule" }));
    await waitFor(() => { expect(posts).toEqual([
        { url: "/api/schedules", body: { target: { scope: "project", projectId: "p1" }, fields: { cadence: "once", name: "inspection", time: "09:00", date: expect.stringMatching(/^\d{4}-\d{2}-\d{2}$/) as unknown, plan: "inspection", missed: "run" } } },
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
    expect(screen.queryByLabelText(/^Prompt/)).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "More options" }));
    expect(await screen.findByRole("combobox", { name: "Time zone" })).toBeInTheDocument();
    expect(screen.queryByRole("combobox", { name: "Agent" })).toBeNull();
    expect(screen.queryByRole("combobox", { name: "Model" })).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Add the schedule" }));
    await waitFor(() => { expect(posts).toEqual([
        { url: "/api/schedules", body: { target: { scope: "project", projectId: "p1" }, fields: { cadence: "daily", name: "Nightly cleanup", time: "09:00", clean: "apply", missed: "run" } } },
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
    expect(screen.getByLabelText(/^Prompt/)).toBeInTheDocument();
  });

  it("shows what each schedule does, and a cleanup's mode", async () => {
    stubFetch(({ url, method }) => {
      if (method === "POST") return json({ starts: [] });
      return readOf(url, { ...SCHEDULES, schedules: [...SCHEDULES.schedules, summary({ id: "cl1", name: "Sweep", kind: "clean", clean: "preview" })] });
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

  it("adds an agent's schedule on a model its agent does not list, and tells it so", async () => {
    const catalog = start();
    await screen.findByText("Tidy twice a week");
    const add = (model: string) => catalog.execute(clickCall("schedule.add", { name: "Nightly", cadence: "daily", time: "08:00", prompt: "Hello", host: "codex", model }));
    await waitFor(async () => { expect(await add("gpt-9")).toMatchObject({ status: "executed", result: { notes: [expect.stringContaining("codex does not list the model gpt-9") as unknown] } }); });
    expect(posts.at(-1)?.body).toMatchObject({ fields: { host: "codex", model: "gpt-9" } });
  });

  it("keeps an effort a schedule has that its model no longer takes, and refuses it to a new one", async () => {
    const mini = { host: "codex", model: "gpt-5.5-mini", effort: "high" };
    stubFetch(({ url, method }) => (method === "POST" ? json({ schedules: [] }) : readOf(url, { ...SCHEDULES, schedules: [...SCHEDULES.schedules, summary({ id: "old1", name: "Nightly mini", ...mini })] })));
    const catalog = start();
    await screen.findByText("Nightly mini");
    await waitFor(async () => {
      const receipt = await catalog.execute(clickCall("schedule.add", { name: "Another", cadence: "daily", time: "08:00", prompt: "Hello", ...mini }));
      expect(receipt).toMatchObject({ status: "failed", detail: expect.stringContaining("does not run gpt-5.5-mini at the effort high") as unknown });
    });
    expect(await catalog.execute(clickCall("schedule.change", { schedule: "p1/old1", name: "Nightly", ...mini }))).toMatchObject({ status: "executed" });
  });

  it("says in its dialog where a schedule belongs, what it does, when it runs next and on which agent", async () => {
    start();
    await userEvent.click(await screen.findByText("Tidy twice a week"));
    const facts = await screen.findByTestId("schedule-facts");
    expect(facts).toHaveTextContent("harbor");
    expect(facts).toHaveTextContent("Mon and Thu");
    expect(facts).toHaveTextContent("Tidy up.");
    expect(facts).toHaveTextContent("codex · gpt-5.5");
    await userEvent.click(screen.getByRole("button", { name: "Close" }));
    await userEvent.click(await screen.findByText("Morning summary"));
    expect(await screen.findByTestId("schedule-facts")).toHaveTextContent("The schedule default");
  });

  it("opens the conversation a run held, and closes the dialog that covered it", async () => {
    stubFetch(({ url, method }) => {
      if (url === "/api/schedules/starts") return json({ starts: [{ ...STARTS[1], shift: null, session: "s-9" }] });
      return method === "POST" ? json({}) : readOf(url);
    });
    start("/schedules", <OpenConversation />);
    await userEvent.click(await screen.findByText("Tidy twice a week"));
    await userEvent.click(await screen.findByRole("button", { name: "Conversation" }));
    expect(await screen.findByText("open: s-9")).toBeInTheDocument();
    await waitFor(() => { expect(screen.queryByRole("dialog")).toBeNull(); });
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
      if (method !== "POST") return readOf(url);
      if (refused) return new Response(JSON.stringify({ error: "internal" }), { status: 500 });
      posts.push({ url, body });
      return json({ schedules: SCHEDULES.schedules });
    });
    start();
    await userEvent.click(await screen.findByRole("button", { name: "Add a schedule" }));
    await userEvent.type(await screen.findByLabelText(/^Name/), "Evening check");
    await userEvent.type(screen.getByLabelText(/^Prompt/), "Check the open decisions.");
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
