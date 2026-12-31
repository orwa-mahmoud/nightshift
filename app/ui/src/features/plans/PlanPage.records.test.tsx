import { agentOf, overviewOf } from "../../../test/agents";
import type { Plan, PlanItem, PlanRoles, AgentDefaults, PlanTeam, StartOptions } from "@contracts/plans";
import { ITEM_STATES } from "@contracts/plans";
import { HOOK_STATES, type HookState } from "@contracts/agents";
import { PERSON_CLICK_HEADER } from "@contracts/delegation";
import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { createMemoryRouter, RouterProvider } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { NO_CATALOGS, NO_LABELS, NO_PERMISSIONS, holdRequests, stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { PlanActions } from "./PlanActions";
import { PlanPage } from "./PlanPage";
import { openAgent } from "../../../test/item-lines";
import { NOTHING_LACKS, NO_PARTS, NO_ROLES, NO_TEMPLATES, NO_WORK } from "../../../test/plans";
import { settingsAnswer } from "../../../test/rule-settings";

const SEAT = { host: "", connection: "", model: "", effort: "" };
const CONTRACT = "# Punch List — Draft\n\n> The enforced to-do for this shift.\n\n## Plan\n\nWhy: a morning that reads itself.\n\n| Part | Owner |\n| --- | --- |\n| Records | Mina |\n";
/** The contract's parts, as the core reads them. */
const OPENING = { heading: "", text: "> The enforced to-do for this shift.", revision: "o1" };
const SECTIONS = CONTRACT.split("## ").slice(1).map((part, at) => ({ heading: part.slice(0, part.indexOf("\n")), text: part.slice(part.indexOf("\n")).trim(), revision: `s${String(at)}` }));

const item = (number: number, title: string, over: Partial<PlanItem> = {}): PlanItem => ({ id: null, number, title, body: "", state: ITEM_STATES.open, builder: null, review: [], reviewing: null, reviewRounds: null, reviewMessage: null, fallback: [], competition: null, ...NO_PARTS, priority: null, ...over });

/** A staged draft of 26 items, none with an id yet. */
const UNTAGGED: readonly PlanItem[] = Array.from({ length: 26 }, (_, index) => item(index + 1, `${String(index + 1)}. Staged item`));

/** A draft where some items carry ids and three share one title. */
const MIXED: readonly PlanItem[] = [
  item(1, "Read the list.", { id: "aa11", state: ITEM_STATES.ticked, builder: { host: "claude", model: "opus" } }),
  item(2, "Read the list."),
  item(3, "Name the file.", { id: "cc33", review: "none", reviewing: null, reviewRounds: null, reviewMessage: null }),
  item(4, "Read the list.", { fallback: [{ host: "codex" }] }),
];

const planOf = (items: readonly PlanItem[]): Plan => ({ key: "draft", path: ".nightshift/staging/plans/draft.md", name: "First draft", updated: null, contract: CONTRACT, gates: ["npm run lint", "npm test"], roles, items, record: null, ...NOTHING_LACKS, gatesText: { heading: "", text: "Item gate: `npm run lint` and `npm test`", revision: "g1" }, opening: OPENING, sections: SECTIONS, team });

let items: readonly PlanItem[];
let workers: AgentDefaults;
let posts: { url: string; body: unknown }[];
/** Whether each change came marked as the person's own click. */
let clicked: boolean[];
let branch: string | null;
let roles: PlanRoles;
let runsAnswer: () => Response;
/** What others changed since the person's last start. */
let changed: string[];
let team: PlanTeam;
/** The plan file has moved into its shift. */
let gone: boolean;
let codexHooks: HookState;
/** Whether the start asks for a profile, and those it offers. */
let profileOptions: Pick<StartOptions, "asksProfile" | "profile" | "profiles">;

const json = (body: unknown, status = 200) => new Response(JSON.stringify(body), { status, headers: { "content-type": "application/json" } });

/** The ids Start's own assignment would give: every item without one gets one, in list order, and nothing else moves. */
const withIds = (list: readonly PlanItem[]): PlanItem[] => list.map((entry) => (entry.id === null ? { ...entry, id: `n${String(entry.number).padStart(3, "0")}` } : entry));

const start = () => {
  const router = createMemoryRouter(
    [
      { path: "/projects/:projectId/plans/:planKey", element: <><PlanActions /><PlanPage /></> },
      { path: "/projects/:projectId", element: <p>Runs of the project</p> },
      { path: "/projects/:projectId/shifts/:shiftId", element: <p>The shift</p> },
    ],
    { initialEntries: ["/projects/p1/plans/draft"] },
  );
  renderWithProviders(<RouterProvider router={router} />);
  return router;
};

describe("a plan's view", () => {
  beforeEach(() => {
    posts = [];
    clicked = [];
    roles = NO_ROLES;
    runsAnswer = () => json({ outcome: "started", shiftId: "draft" });
    changed = [];
    gone = false;
    codexHooks = HOOK_STATES.on;
    profileOptions = { asksProfile: false, profile: null, profiles: [] };
    team = NOTHING_LACKS.team;
    branch = "shift/2026-12-06-a-local-ui";
    workers = { coordinator: { host: "claude", connection: "", model: "opus", effort: "high" }, builder: SEAT, reviewer: SEAT };
    stubFetch(({ url, method, body, headers }) => {
      if (url.includes("/permissions?")) return json(NO_PERMISSIONS);
      if (url.endsWith("/catalogs")) return json(NO_CATALOGS);
      if (url.endsWith("/labels")) return json(NO_LABELS);
      if (method === "POST") {
        posts.push({ url, body });
        clicked.push(headers.has(PERSON_CLICK_HEADER));
        if (url.endsWith("/item-ids") || url.endsWith("/edits")) {
          items = withIds(items);
          return json({ plan: planOf(items) });
        }
        if (url.endsWith("/shifts")) return runsAnswer();
        return json({ plan: planOf(items) });
      }
      if (url.endsWith("/contract-templates")) return json(NO_TEMPLATES);
      if (url.includes("/settings?")) return json(settingsAnswer([]));
      if (url.startsWith("/api/councils")) return json({ councils: [] });
      if (url === "/api/projects") return json({ listPath: "/list", projects: [{ id: "p1", name: "harbor", path: "/work/harbor", state: "ready" }] });
      if (url === "/api/agents") return json(overviewOf(["claude", "codex"]));
      if (url === "/api/agents/claude") return json(agentOf("claude", ["opus"]));
      if (url === "/api/agents/codex") {
        const codex = agentOf("codex", ["gpt-5"]);
        return json({ ...codex, plugin: { ...codex.plugin, hooks: codexHooks } });
      }
      if (url.endsWith("/work")) return json({ work: NO_WORK });
      if (url.endsWith("/agent-defaults")) return json({ agents: workers });
      if (url.includes("/branch-name?")) return json({ problem: url.endsWith("my%20new%20branch") ? { kind: "spaces", said: "it has spaces" } : null });
      if (url.endsWith("/start-options")) return json({ branch, branches: ["main", "shift/2026-12-06-a-local-ui"], settings: ["mina", "one-core"], coordinator: workers.coordinator, changed, ...profileOptions });
      if (gone) return json({ error: "not-found" }, 404);
      return json({ plan: planOf(items) });
    });
  });

  afterEach(() => vi.unstubAllGlobals());

  it("shows every item of a staged draft before any has an id", async () => {
    items = UNTAGGED;
    start();
    // The page opens with the first of a long plan's items, and the others follow.
    await screen.findAllByTestId("plan-item");
    const numbers = () => screen.getAllByTestId("plan-item").map((card) => card.getAttribute("data-number"));
    await waitFor(() => { expect(numbers()).toEqual(UNTAGGED.map((entry) => String(entry.number))); });
    expect(screen.getAllByTestId("plan-item")[25]).toHaveTextContent("26. Staged item");
    // Reading the plan asks for nothing that writes.
    expect(posts).toEqual([]);
  });

  it("opens a record an item links to, read from the plan's own folder, and leaves a link out of the project as its text", async () => {
    items = [item(1, "Show a tie.", { what: "- [e2e4](../../runs/word-tools/inbox/decisions/show-a-tie-e2e4.md)\n- [away](../../../../secrets.md)" })];
    start();
    const body = await screen.findByTestId("plan-item-body");
    expect(within(body).getByRole("link", { name: "e2e4" })).toHaveAttribute("href", "/api/projects/p1/record-files/.nightshift/runs/word-tools/inbox/decisions/show-a-tie-e2e4.md");
    expect(within(body).queryByRole("link", { name: "away" })).toBeNull();
  });

  it("keeps order, state and who each item names across giving ids and reopening, and saves to the item by its place and never its title", async () => {
    items = MIXED;
    start();
    const before = await screen.findAllByTestId("plan-item");
    const read = (cards: HTMLElement[]) => cards.map((card) => [card.getAttribute("data-number"), card.textContent.includes("Done"), within(card).getByTestId("plan-item-roles").textContent]);
    const shown = read(before);
    expect(shown[0]?.[2]).toContain("Builderclaude · opus");
    expect(shown[2]?.[2]).toContain("ReviewersNo review");
    expect(before.map((card) => card.getAttribute("data-item"))).toEqual(["aa11", "", "cc33", ""]);
    expect(shown.map(([, done]) => done)).toEqual([true, false, false, false]);
    const noReview = async (card: HTMLElement) => {
      await openAgent(card, "Reviewer");
      await userEvent.click(within(card).getByRole("combobox", { name: "Agent and model of Reviewer" }));
      await userEvent.click(await screen.findByRole("option", { name: "No review" }));
      await userEvent.click(within(card).getByRole("button", { name: /^Close: Reviewers, / }));
    };

    // The fourth item shares its title with the first two and has no id yet.
    await noReview(before[3] ?? document.body);
    await waitFor(() => { expect(posts).toHaveLength(1); });
    expect(posts[0]).toMatchObject({ url: "/api/projects/p1/plans/draft/edits", body: { op: "agent", at: "reviewer", item: 4, to: "none" } });

    // The plan as it stands after the ids: the same items in the same places.
    await waitFor(() => { expect(screen.getAllByTestId("plan-item").map((card) => card.getAttribute("data-item"))).toEqual(["aa11", "n002", "cc33", "n004"]); });
    expect(read(screen.getAllByTestId("plan-item"))).toEqual(shown);

    // An item that has its id is saved by it, with no second assignment.
    await noReview(screen.getAllByTestId("plan-item")[1] ?? document.body);
    await waitFor(() => { expect(posts).toHaveLength(2); });
    expect(posts[1]?.body).toMatchObject({ item: "n002", to: "none" });
  });

  it("lays the plan out as its gates, items and contract, with the contract read as text", async () => {
    items = MIXED;
    start();
    const gates = await screen.findByTestId("plan-gates");
    expect(within(gates).getAllByTestId("plan-gate").map((gate) => [gate.textContent, gate.closest("[data-category]")?.getAttribute("data-category")])).toEqual([["npm run lint", "formatLint"], ["npm test", "tests"]]);
    await userEvent.click(await screen.findByRole("radio", { name: "Contract" }));
    expect(screen.getByRole("link", { name: "Open the file" })).toHaveAttribute("href", "/api/projects/p1/record-files/.nightshift/staging/plans/draft.md");
    const contract = screen.getByTestId("plan-contract");
    expect(within(contract).getAllByRole("heading", { level: 3 }).map((heading) => heading.textContent)).toEqual(["Opening", "Plan"]);
    expect(await within(contract).findByRole("cell", { name: "Records" })).toBeInTheDocument();
    expect(contract.querySelector("pre")).toBeNull();
    for (const mark of ["## ", "| ---", "# Punch List"]) expect(contract.textContent, mark).not.toContain(mark);
  });

  it("starts the plan from its view on the branch and settings chosen, with today's branch and the project's rules already in place", async () => {
    items = MIXED;
    const router = start();
    await screen.findAllByTestId("plan-item");
    await userEvent.click(screen.getByRole("button", { name: "Start this plan" }));
    const dialog = await screen.findByTestId("start-dialog");
    await userEvent.click(within(dialog).getByRole("button", { name: "Change: Branch" }));
    expect(await within(dialog).findByRole("radio", { name: "Let the agent decide" })).toBeChecked();
    await userEvent.type(within(dialog).getByRole("textbox", { name: "How to name it (optional)" }), "after the export");
    // The project's branches are a list of their own, on today's branch.
    await userEvent.click(within(dialog).getByRole("radio", { name: "Use a branch the project has" }));
    expect(within(dialog).getByRole("combobox", { name: "Branch" })).toHaveValue("shift/2026-12-06-a-local-ui");
    await userEvent.click(within(dialog).getByRole("radio", { name: "Start a new branch" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Change: How the shift works" }));
    expect(await within(dialog).findByRole("combobox", { name: "Settings" })).toHaveValue("The project's own rules");
    // The coordinator default is in place, with its effort.
    expect(within(dialog).getByRole("combobox", { name: "Coordinator's agent and model" })).toHaveValue("claude · opus · high");
    expect(within(dialog).queryByTestId("hooks-missing")).toBeNull();

    await userEvent.type(within(dialog).getByRole("textbox", { name: "Name of the new branch" }), "shift/retry-the-export");
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Settings" }));
    await userEvent.click(await screen.findByRole("option", { name: "one-core" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Start in the background" }));
    await waitFor(() => { expect(posts).toEqual([{ url: "/api/projects/p1/shifts", body: { plan: "draft", host: "claude", background: true, model: "opus", effort: "high", branch: "shift/retry-the-export", settings: "one-core" } }]); });
    expect(clicked).toEqual([true]);
    await waitFor(() => { expect(router.state.location).toMatchObject({ pathname: "/projects/p1/shifts/draft" }); });
  });

  it.each([["Night", { profile: "night" }], ["No profile", {}]])("waits for a profile when the plan has none, and starts with the answer %s", async (answer, sent) => {
    items = MIXED;
    profileOptions = { asksProfile: true, profile: null, profiles: [{ key: "night", title: "Night" }] };
    start();
    await screen.findAllByTestId("plan-item");
    await userEvent.click(screen.getByRole("button", { name: "Start this plan" }));
    const dialog = await screen.findByTestId("start-dialog");
    const go = await within(dialog).findByRole("button", { name: "Start in the background" });
    expect(go).toBeDisabled();
    await userEvent.click(within(within(dialog).getByTestId("start-profile")).getByRole("combobox"));
    await userEvent.click(await screen.findByRole("option", { name: answer }));
    await userEvent.click(go);
    await waitFor(() => { expect(posts).toHaveLength(1); });
    expect(posts[0]?.body).toEqual({ plan: "draft", host: "claude", background: true, model: "opus", effort: "high", ...sent });
  });

  it("leaves a person who went to another page while the agent came up where they are", async () => {
    items = MIXED;
    const router = start();
    await screen.findAllByTestId("plan-item");
    await userEvent.click(screen.getByRole("button", { name: "Start this plan" }));
    const go = within(await screen.findByTestId("start-dialog")).getByRole("button", { name: "Start in the background" });
    await waitFor(() => { expect(go).toBeEnabled(); });
    const answer = holdRequests("POST");
    await userEvent.click(go);
    await act(() => router.navigate("/projects/p1"));
    // An action is answered once the screen had its half second to catch up with it.
    await act(async () => {
      answer();
      await new Promise((resolve) => { setTimeout(resolve, 700); });
    });
    expect(router.state.location.pathname).toBe("/projects/p1");
  });

  it("says what is wrong with a branch name before the start, keeps both texts, and sends only the one chosen", async () => {
    items = MIXED;
    start();
    await screen.findAllByTestId("plan-item");
    await userEvent.click(screen.getByRole("button", { name: "Start this plan" }));
    const dialog = await screen.findByTestId("start-dialog");
    const go = within(dialog).getByRole("button", { name: "Start in the background" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Change: Branch" }));
    await userEvent.type(await within(dialog).findByRole("textbox", { name: "How to name it (optional)" }), "after the main feature");
    await userEvent.click(within(dialog).getByRole("radio", { name: "Start a new branch" }));
    const name = within(dialog).getByRole("textbox", { name: "Name of the new branch" });
    expect(await within(dialog).findByText("Type a name, or let the agent decide.")).toBeInTheDocument();
    expect(go).toBeDisabled();
    await userEvent.type(name, "my new branch");
    expect(await within(dialog).findByText("A branch name cannot hold spaces. Use hyphens instead.")).toBeInTheDocument();
    expect(go).toBeDisabled();
    expect(posts).toEqual([]);
    await userEvent.click(within(dialog).getByRole("radio", { name: "Let the agent decide" }));
    expect(within(dialog).getByRole("textbox", { name: "How to name it (optional)" })).toHaveValue("after the main feature");
    await userEvent.click(within(dialog).getByRole("radio", { name: "Start a new branch" }));
    expect(within(dialog).getByRole("textbox", { name: "Name of the new branch" })).toHaveValue("my new branch");
    await userEvent.click(within(dialog).getByRole("radio", { name: "Let the agent decide" }));
    await userEvent.click(go);
    await waitFor(() => { expect(posts).toEqual([{ url: "/api/projects/p1/shifts", body: { plan: "draft", host: "claude", background: true, model: "opus", effort: "high", branchInstruction: "after the main feature" } }]); });
  });

  it("starts on a branch the project has, and never on one it does not", async () => {
    items = MIXED;
    start();
    await screen.findAllByTestId("plan-item");
    await userEvent.click(screen.getByRole("button", { name: "Start this plan" }));
    const dialog = await screen.findByTestId("start-dialog");
    await userEvent.click(within(dialog).getByRole("button", { name: "Change: Branch" }));
    await userEvent.click(await within(dialog).findByRole("radio", { name: "Use a branch the project has" }));
    const list = within(dialog).getByRole("combobox", { name: "Branch" });
    await userEvent.click(list);
    await userEvent.keyboard("mian");
    expect(await within(dialog).findByText("No branch that is free is called that.")).toBeInTheDocument();
    await userEvent.clear(list);
    await userEvent.click(await screen.findByRole("option", { name: "main" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Start in the background" }));
    await waitFor(() => { expect(posts).toEqual([{ url: "/api/projects/p1/shifts", body: { plan: "draft", host: "claude", background: true, model: "opus", effort: "high", branch: "main" } }]); });
  });

  it("starts on the plan's own Coordinator with its effort, which the window shows by name", async () => {
    items = MIXED;
    team = { coordinator: { host: "codex", connection: "", model: "gpt-5", effort: "high" }, onlyDirects: false, builders: null, commits: { value: "builders", source: "built-in" } };
    start();
    await screen.findAllByTestId("plan-item");
    await userEvent.click(screen.getByRole("button", { name: "Start this plan" }));
    const dialog = await screen.findByTestId("start-dialog");
    await waitFor(() => { expect(within(dialog).getByRole("combobox", { name: "Coordinator's agent and model" })).toHaveValue("codex · gpt-5 · high"); });
    await userEvent.click(within(dialog).getByRole("button", { name: "Start in the background" }));
    await waitFor(() => { expect(posts).toEqual([{ url: "/api/projects/p1/shifts", body: { plan: "draft", host: "codex", background: true, model: "gpt-5", effort: "high" } }]); });
  });

  it("starts on another agent than the project's default, and warns first when its hooks do not run", async () => {
    items = MIXED;
    codexHooks = HOOK_STATES.off;
    start();
    await screen.findAllByTestId("plan-item");
    await userEvent.click(screen.getByRole("button", { name: "Start this plan" }));
    const dialog = await screen.findByTestId("start-dialog");
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Coordinator's agent and model" }));
    await userEvent.click(await screen.findByRole("option", { name: /gpt-5/ }));
    const warning = await within(dialog).findByTestId("hooks-missing");
    expect(within(warning).getByTestId("fix-steps")).toHaveTextContent("/hooks");
    codexHooks = HOOK_STATES.on;
    await userEvent.click(within(warning).getByRole("button", { name: "Check again" }));
    await waitFor(() => { expect(within(dialog).queryByTestId("hooks-missing")).toBeNull(); });
    await userEvent.click(within(dialog).getByRole("button", { name: "Start in the background" }));
    await waitFor(() => { expect(posts).toEqual([{ url: "/api/projects/p1/shifts", body: { plan: "draft", host: "codex", background: true, model: "gpt-5" } }]); });
  });

  it("keeps why the agent did not start when the plan has already become a shift", async () => {
    items = MIXED;
    runsAnswer = () => {
      gone = true;
      return json({ error: "shift-action-failed", detail: "the claude CLI exited at once" }, 409);
    };
    const router = start();
    await screen.findAllByTestId("plan-item");
    await userEvent.click(screen.getByRole("button", { name: "Start this plan" }));
    await userEvent.click(within(await screen.findByTestId("start-dialog")).getByRole("button", { name: "Start in the background" }));
    const moved = await screen.findByTestId("plan-moved-on");
    expect(moved).toHaveTextContent("the claude CLI exited at once");
    await userEvent.click(within(moved).getByRole("button", { name: "Open the shifts" }));
    expect(router.state.location).toMatchObject({ pathname: "/projects/p1", search: "?tab=shifts" });
  });

  it("starts in one click on today's choices, and asks for the agent only when the project names no coordinator", async () => {
    items = MIXED;
    workers = { coordinator: SEAT, builder: SEAT, reviewer: SEAT };
    start();
    await screen.findAllByTestId("plan-item");
    await userEvent.click(screen.getByRole("button", { name: "Start this plan" }));
    const dialog = await screen.findByTestId("start-dialog");
    const go = within(dialog).getByRole("button", { name: "Start in the background" });
    expect(go).toBeDisabled();
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Coordinator's agent and model" }));
    await userEvent.click(await screen.findByRole("option", { name: /gpt-5/ }));
    await userEvent.click(go);
    await waitFor(() => { expect(posts).toEqual([{ url: "/api/projects/p1/shifts", body: { plan: "draft", host: "codex", background: true, model: "gpt-5" } }]); });
  });

  it("names the rules and the plan others changed since the last start, and starts with nothing to accept", async () => {
    items = MIXED;
    changed = ["rules.json", "plans/draft/contract.md"];
    start();
    await screen.findAllByTestId("plan-item");
    await userEvent.click(screen.getByRole("button", { name: "Start this plan" }));
    const dialog = await screen.findByTestId("start-dialog");
    expect(within(dialog).getByTestId("start-changed")).toHaveTextContent("rules.json, plans/draft/contract.md");
    await userEvent.click(within(dialog).getByRole("button", { name: "Start in the background" }));
    await waitFor(() => { expect(posts.map((post) => post.url)).toEqual(["/api/projects/p1/shifts"]); });
  });

  it("asks whether the person trusts the folder when the agent does, and starts again only once they say so", async () => {
    items = MIXED;
    runsAnswer = () => json({ error: "folder-untrusted" }, 409);
    start();
    await screen.findAllByTestId("plan-item");
    await userEvent.click(screen.getByRole("button", { name: "Start this plan" }));
    const dialog = await screen.findByTestId("start-dialog");
    await userEvent.click(within(dialog).getByRole("button", { name: "Start in the background" }));
    const trust = await within(dialog).findByRole("button", { name: "Trust the folder and start" });
    expect(posts.at(-1)?.body).not.toHaveProperty("trustFolder");
    await userEvent.click(trust);
    await waitFor(() => { expect(posts.at(-1)?.body).toMatchObject({ trustFolder: true }); });
  });

  it("starts on the coordinator the plan names, even when the project names none", async () => {
    items = MIXED;
    roles = { ...NO_ROLES, builder: { host: "codex", model: "gpt-5" } };
    workers = { coordinator: SEAT, builder: SEAT, reviewer: SEAT };
    start();
    await screen.findAllByTestId("plan-item");
    await userEvent.click(screen.getByRole("button", { name: "Start this plan" }));
    const dialog = await screen.findByTestId("start-dialog");
    await userEvent.click(within(dialog).getByRole("button", { name: "Start in the background" }));
    await waitFor(() => { expect(posts).toEqual([{ url: "/api/projects/p1/shifts", body: { plan: "draft", host: "codex", background: true, model: "gpt-5" } }]); });
  });
});
