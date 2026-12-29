import type { AgentModel } from "@contracts/agents";
import type { Assignment, Plan, PlanAgent, PlanCompetition, PlanItem } from "@contracts/plans";
import { AGREEMENTS, ITEM_STATES } from "@contracts/plans";
import { ActionCatalog } from "@shared/catalog/catalog";
import { clickCall } from "@shared/catalog/context";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { createMemoryRouter, RouterProvider } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { agentOf, connectionOf, modelOf, overviewOf } from "../../../../test/agents";
import { characterOf, charactersOf } from "../../../../test/characters";
import { NO_LABELS, NO_PERMISSIONS, stubFetch } from "../../../../test/fetch-stub";
import { NO_PARTS, NO_ROLES, NO_WORK, NOTHING_LACKS, planAgent } from "../../../../test/plans";
import { renderWithProviders } from "../../../../test/render";
import { PLAN_ACTIONS } from "../action-keys";
import { PlanActions } from "../PlanActions";
import { PlanPage } from "../PlanPage";

const ADA = { id: "k3x9", name: "Ada" };
const PDF = { source: "personal", key: "pdf" };
const CHARTS = { source: "personal", key: "charts" };
const own = <T,>(value: T) => ({ value, from: "assignment" as const });

const item = (over: Partial<PlanItem> = {}): PlanItem => ({ id: "r1ad", number: 1, title: "Read the gauges.", body: "", state: ITEM_STATES.open, builder: null, review: [], reviewing: null, reviewRounds: null, reviewMessage: null, fallback: [], competition: null, priority: null, ...NO_PARTS, ...over });
const competitionOf = (over: Partial<PlanCompetition> = {}): PlanCompetition => ({ count: 2, pace: "together", groupSize: null, paceWords: "all at once", candidates: [null, null], judge: { person: false, coordinator: true, agents: [] }, strategy: "coordinator", unworkable: null, ...over });

let plan: Plan;
let agents: readonly PlanAgent[];
let askedAgents: readonly PlanAgent[];
let posts: { path: string; body: unknown }[];
let effortsOfClaude: AgentModel[];

const start = () => {
  const catalog = new ActionCatalog();
  const router = createMemoryRouter([{ path: "/projects/:projectId/plans/:planKey", element: <><PlanActions /><PlanPage /></> }], { initialEntries: ["/projects/p1/plans/tides"] });
  renderWithProviders(<RouterProvider router={router} />, { catalog });
  return catalog;
};

/** The fields of one agent of the item, open. */
const fieldsOf = async (name: string): Promise<HTMLElement> => {
  const card = await screen.findByTestId("plan-item");
  await userEvent.click(within(card).getByRole("button", { name: /^Change who works:/ }));
  const row = within(card).getByRole("group", { name });
  await userEvent.click(within(row).getByRole("button", { name: `Change: ${name}` }));
  return row;
};
const choose = async (row: HTMLElement, field: string, option: string) => {
  await userEvent.click(within(row).getByRole("combobox", { name: field }));
  await userEvent.click(await screen.findByRole("option", { name: option }));
};
const written = () => posts.map(({ body }) => body);

describe("who works on an item of a plan", () => {
  beforeEach(() => {
    posts = [];
    agents = [];
    askedAgents = [];
    effortsOfClaude = [];
    plan = { key: "tides", name: "Tides", path: null, updated: null, contract: "", gates: [], roles: NO_ROLES, record: null, ...NOTHING_LACKS, items: [item()] };
    stubFetch(({ url, method, body }) => {
      if (url.includes("/permissions?")) return Response.json(NO_PERMISSIONS);
      if (method === "POST") {
        posts.push({ path: url.replace("/api/projects/p1/plans/tides/", ""), body });
        return Response.json({ plan, itemId: null });
      }
      if (url === "/api/characters") {
        return Response.json(charactersOf([
          characterOf("k3x9", "Ada", { skills: [{ ...PDF, enabled: true }, { ...CHARTS, enabled: false }], preferredSeats: [{ host: "codex", connection: null, model: "gone", effort: null }, { host: "claude", connection: null, model: "opus", effort: "high" }] }),
          characterOf("b2b2", "Bo", { retired: true }),
        ]));
      }
      if (url === "/api/skills") return Response.json({ sources: [{ id: "personal", kind: "personal", name: "", state: "ready" }], skills: [{ ...PDF, description: "Read forms." }, { ...CHARTS, description: "Draw charts." }], problems: [] });
      if (url.endsWith("/plans/tides/agents")) return Response.json({ agents, misread: [] });
      if (url.endsWith("/plans/tides/agents?host=codex&model=gpt-5")) return Response.json({ agents: askedAgents, misread: [] });
      if (url.endsWith("/start-options")) return Response.json({ branch: "main", branches: ["main"], settings: [], coordinator: { host: "", model: "", effort: "" }, changed: [] });
      if (url.endsWith("/work")) return Response.json({ work: NO_WORK });
      if (url.startsWith("/api/councils")) return Response.json({ councils: [] });
      if (url === "/api/projects") return Response.json({ listPath: "", projects: [] });
      if (url === "/api/agents") return Response.json(overviewOf(["claude", "codex"]));
      if (url === "/api/agents/claude") return Response.json(agentOf("claude", ["opus", "haiku"], effortsOfClaude.length === 0 ? {} : { connections: [connectionOf("sign-in", { models: effortsOfClaude })] }));
      if (url === "/api/agents/codex") return Response.json(agentOf("codex", ["gpt-5"]));
      if (url.endsWith("/agent-defaults")) return Response.json({ agents: { coordinator: { host: "" }, builder: { host: "" }, reviewer: { host: "" } } });
      if (url.endsWith("/labels")) return Response.json(NO_LABELS);
      return Response.json({ plan });
    });
  });
  afterEach(() => vi.unstubAllGlobals());

  it("offers the characters in use and none at all, and writes the one picked beside the agent the line names", async () => {
    plan = { ...plan, items: [item({ builder: { host: "claude", model: "haiku" } })] };
    start();
    const builder = await fieldsOf("Builder");
    await userEvent.click(await within(builder).findByRole("combobox", { name: "Character of Builder" }));
    await waitFor(() => { expect(screen.getAllByRole("option").map((option) => option.textContent)).toEqual(["No character", "Ada"]); });
    await userEvent.click(screen.getByRole("option", { name: "Ada" }));
    await waitFor(() => { expect(written()).toEqual([{ op: "agent", item: "r1ad", at: "builder", was: { host: "claude", model: "haiku" }, to: { host: "claude", model: "haiku", character: ADA } }]); });
  });

  it("keeps the effort while the new model takes it, and drops it where it does not", async () => {
    const withEfforts = (id: string, efforts: string[]) => modelOf(id, { efforts });
    effortsOfClaude = [withEfforts("opus", ["low", "high"]), withEfforts("haiku", ["low"]), withEfforts("sonnet", ["low", "high"])];
    const was = { host: "claude", model: "opus", effort: "high" };
    plan = { ...plan, items: [item({ builder: was })] };
    start();
    const builder = await fieldsOf("Builder");
    await choose(builder, "Agent and model of Builder", "claude · sonnet");
    await waitFor(() => { expect(written()).toEqual([{ op: "agent", item: "r1ad", at: "builder", was, to: { host: "claude", model: "sonnet", effort: "high" } }]); });
    await waitFor(() => { expect(within(builder).getByRole("combobox", { name: "Agent and model of Builder" })).toBeEnabled(); });
    await choose(builder, "Agent and model of Builder", "claude · haiku");
    await waitFor(() => { expect(written()[1]).toEqual({ op: "agent", item: "r1ad", at: "builder", was, to: { host: "claude", model: "haiku" } }); });
  });

  it("suggests the model a character prefers only where its agent offers it, and takes it on a click", async () => {
    plan = { ...plan, items: [item({ builder: { host: "claude", model: "haiku", character: ADA } })] };
    start();
    const builder = await fieldsOf("Builder");
    const suggestion = await within(builder).findByTestId("use-preferred");
    expect(suggestion).toHaveTextContent("claude · opus");
    await userEvent.click(suggestion);
    await waitFor(() => { expect(written()).toEqual([{ op: "agent", item: "r1ad", at: "builder", was: { host: "claude", model: "haiku", character: ADA }, to: { host: "claude", model: "opus", effort: "high", character: ADA } }]); });
  });

  it("switches a skill for this assignment alone, and goes back to the character's own choices", async () => {
    const reviewer: Assignment = { host: "codex", model: "gpt-5", character: ADA, skills: [{ ...PDF, on: false }] };
    plan = { ...plan, items: [item({ builder: { host: "claude", model: "opus", character: ADA }, review: [reviewer] })] };
    start();
    const row = await fieldsOf("Reviewer");
    await userEvent.click(await within(row).findByRole("button", { name: "Skills: 0 of 2 on" }));
    await userEvent.click(await within(row).findByRole("switch", { name: /charts/ }));
    await waitFor(() => { expect(written()).toEqual([{ op: "agent", item: "r1ad", at: "reviewer", entry: 1, was: reviewer, to: { ...reviewer, skills: [{ ...PDF, on: false }, { ...CHARTS, on: true }] } }]); });
    const back = within(row).getByRole("button", { name: "Back to Ada's own choices" });
    await waitFor(() => { expect(back).toBeEnabled(); });
    await userEvent.click(back);
    await waitFor(() => { expect(written()[1]).toEqual({ op: "agent", item: "r1ad", at: "reviewer", entry: 1, was: reviewer, to: { character: ADA } }); });
  });

  it("adds a second Reviewer to an item, says how they agree, and takes one off again", async () => {
    const [codex, claude] = [{ host: "codex" }, { host: "claude", model: "opus" }];
    plan = { ...plan, roles: { ...NO_ROLES, review: [codex, claude], reviewing: AGREEMENTS.everyone }, items: [item({ review: [codex, claude] }), item({ id: "d2aw", number: 2, title: "Draw." })] };
    start();
    const [first, second] = await screen.findAllByTestId("item-agents");
    if (first === undefined || second === undefined) throw new Error("two items are expected");
    await userEvent.click(within(first).getByRole("button", { name: /^Change who works/ }));
    const own = within(first).getByRole("group", { name: "Reviewers" });
    // The item says nothing of how they agree, so the plan's way holds.
    expect(within(own).getByRole("radio", { name: "Everyone approves" })).toBeChecked();
    await userEvent.click(within(own).getByRole("radio", { name: "Majority vote" }));
    await waitFor(() => { expect(posts).toEqual([{ path: "items/r1ad/assignment", body: { reviewing: "majority" } }]); });
    await userEvent.click(within(own).getByRole("button", { name: "Remove Reviewer 2" }));
    await waitFor(() => { expect(written()).toContainEqual({ op: "agent", item: "r1ad", at: "reviewer", entry: 2, was: claude, to: null }); });

    // An item that names nobody shows the plan's Reviewers, and can go without.
    await userEvent.click(within(second).getByRole("button", { name: /^Change who works/ }));
    const plans = within(second).getByTestId("plans-reviewers");
    expect(plans).toHaveTextContent("Reviewer 2:claude · opus");
    await userEvent.click(within(second).getByRole("button", { name: "No review" }));
    await waitFor(() => { expect(written()).toContainEqual({ op: "agent", item: "d2aw", at: "reviewer", to: "none" }); });
  });

  it("names a character that is missing or retired before the start, each with a way out that keeps the rest of the line", async () => {
    plan = { ...plan, team: { coordinator: { host: "claude", character: { id: "b2b2", name: "Bo" } }, onlyDirects: false, builders: null, commits: { value: "builders", source: "built-in" } }, items: [item({ builder: { host: "codex", character: { id: "z9z9", name: "Zed" }, skills: [{ ...PDF, on: true }] } })] };
    agents = [
      planAgent("coordinator", "claude", { problems: [{ kind: "retired-character", from: "assignment", character: { id: "b2b2", name: "Bo" } }] }),
      planAgent("builder", "codex", { item: 1, problems: [{ kind: "unknown-character", from: "assignment", character: { id: "z9z9", name: "Zed" } }] }),
    ];
    start();
    const [coordinator, builder] = await screen.findAllByTestId("plan-problem");
    if (coordinator === undefined || builder === undefined) throw new Error("two problems are expected");
    expect(coordinator).toHaveTextContent("Bo is retired");
    expect(builder).toHaveTextContent("Item 1, Builder");
    await userEvent.click(within(builder).getByRole("button", { name: /^Use no character/ }));
    await waitFor(() => { expect(posts).toMatchObject([{ path: "edits", body: { op: "agent", item: "r1ad", at: "builder", to: { host: "codex" } } }]); });
    await userEvent.click(within(builder).getByRole("button", { name: /^Choose another/ }));
    const fields = await within(screen.getByTestId("plan-item")).findByTestId("assignment-fields");
    expect(within(fields).getByRole("combobox", { name: "Character of Builder" })).toHaveValue("Zed (not on this computer)");
  });

  it("says once what every item misses by the plan's own line, and switches a lost skill off there", async () => {
    const problems: PlanAgent["problems"] = [{ kind: "missing-skill", from: "character", skill: PDF }];
    plan = { ...plan, roles: { ...NO_ROLES, review: [{ host: "codex", character: ADA }], reviewing: null, reviewRounds: null, reviewMessage: null }, items: [item(), item({ id: "d2aw", number: 2, title: "Draw." })] };
    agents = [1, 2].map((number) => planAgent("reviewer", "codex", { item: number, host: { value: "codex", from: "plan" }, character: { value: ADA, from: "plan" }, problems }));
    start();
    const only = await screen.findByTestId("plan-problem");
    await waitFor(() => { expect(only).toHaveTextContent("Every item, Reviewer"); });
    await userEvent.click(within(only).getByRole("button", { name: /^Switch the skill off/ }));
    await waitFor(() => { expect(posts).toEqual([{ path: "edits", body: { op: "agent", at: "reviewer", entry: 1, was: { host: "codex", character: ADA }, to: { host: "codex", character: ADA, skills: [{ ...PDF, on: false }] } } }]); });
  });

  it("flags a model its agent no longer offers", async () => {
    plan = { ...plan, items: [item({ builder: { host: "codex", model: "gpt-4" } })] };
    agents = [planAgent("builder", "codex", { item: 1, model: own("gpt-4") })];
    start();
    expect(await screen.findByTestId("plan-problem")).toHaveTextContent("gpt-4");
  });

  it("keeps the judging strategy apart from the Judges, and offers a vote only once there is a Judge", async () => {
    plan = { ...plan, items: [item({ competition: competitionOf() })] };
    start();
    const card = await screen.findByTestId("plan-item");
    await userEvent.click(within(card).getByRole("button", { name: /^Change who works:/ }));
    const judges = within(card).getByTestId("judges");
    expect(within(judges).getByRole("radio", { name: "Majority vote" })).toBeDisabled();
    await choose(judges, "Add a Judge", "codex · gpt-5");
    await waitFor(() => { expect(written()).toEqual([{ op: "agent", item: "r1ad", at: "judge", to: { host: "codex", model: "gpt-5" } }]); });
  });

  it("makes an item a competition from the item itself, and shows its Judges and how they decide", async () => {
    start();
    const card = await screen.findByTestId("plan-item");
    await userEvent.click(within(card).getByRole("button", { name: /^Let several Builders compete/ }));
    await waitFor(() => { expect(written()).toEqual([{ op: "competition", item: "r1ad", count: 2 }]); });
    expect(within(card).getByTestId("competition")).toBeVisible();
  });

  it("goes from the team above the items to where every item's Reviewer is chosen", async () => {
    start();
    const review = within(await screen.findByTestId("plan-team")).getByRole("group", { name: "Review of every item" });
    expect(review).toHaveTextContent("Nobody");
    await userEvent.click(within(review).getByRole("button", { name: /^Change/ }));
    const team = await screen.findByTestId("team-settings");
    await choose(team, "Agent and model of Reviewer", "codex · gpt-5");
    await waitFor(() => { expect(written()).toEqual([{ op: "agent", at: "reviewer", to: { host: "codex", model: "gpt-5" } }]); });
  });

  it("asks before a competition that ends takes the agents it names out of the plan", async () => {
    const judge = { person: false, coordinator: false, agents: [{ host: "codex" }] };
    plan = { ...plan, items: [item({ competition: competitionOf({ judge, candidates: [{ host: "claude" }, null] }) })] };
    start();
    const card = await screen.findByTestId("plan-item");
    await userEvent.click(within(card).getByRole("button", { name: /^Change who works:/ }));
    await userEvent.click(within(card).getByRole("radio", { name: "One Builder" }));
    const asked = await screen.findByRole("dialog", { name: "Take named agents out of the plan?" });
    expect(asked).toHaveTextContent(/Builder of candidate 1: .* and Judge 1: /);
    expect(posts).toEqual([]);
    await userEvent.click(within(asked).getByRole("button", { name: "Take them out" }));
    await waitFor(() => { expect(written()).toEqual([{ op: "competition", item: "r1ad", count: 1 }]); });
  });

  it("sets a vote, a Judge's character and a candidate's Builder, each leaving the others", async () => {
    const judge = { person: false, coordinator: false, agents: [{ host: "claude" }, { host: "codex" }] };
    plan = { ...plan, items: [item({ competition: competitionOf({ judge, candidates: [{ host: "claude", character: ADA }, null] }) })] };
    start();
    const second = await fieldsOf("Judge 2");
    await choose(second, "Character of Judge 2", "Ada");
    const judges = screen.getByTestId("judges");
    await userEvent.click(within(judges).getByRole("radio", { name: "Ranked voting" }));
    const candidate = screen.getByRole("group", { name: "Builder of candidate 2" });
    await userEvent.click(within(candidate).getByRole("button", { name: /^Change/ }));
    await choose(candidate, "Agent and model of Builder of candidate 2", "codex · gpt-5");
    await waitFor(() => {
      expect(written()).toEqual([
        { op: "agent", item: "r1ad", at: "judge", entry: 2, was: { host: "codex" }, to: { host: "codex", character: ADA } },
        { op: "competition", item: "r1ad", strategy: "ranked" },
        { op: "agent", item: "r1ad", at: "candidate", entry: 2, was: null, to: { host: "codex", model: "gpt-5" } },
      ]);
    });
  });

  it("shows a Judge nobody can read in its place, and changes and removes the one that was clicked", async () => {
    const judge = { person: true, coordinator: false, agents: [{ host: "claude" }, { unread: { words: "the fast one", why: "\"the\" is not an agent Nightshift knows" } }, { host: "codex" }] };
    plan = { ...plan, items: [item({ competition: competitionOf({ judge, strategy: "majority" }) })] };
    start();
    const third = await fieldsOf("Judge 3");
    expect(screen.getByRole("group", { name: "Judge 2" })).toHaveTextContent("the fast one");
    expect(screen.getByTestId("how-it-ends")).toHaveTextContent("recommended to you, and you decide");
    await userEvent.click(within(third).getByRole("button", { name: "Remove Judge 3" }));
    await waitFor(() => { expect(written()).toEqual([{ op: "agent", item: "r1ad", at: "judge", entry: 3, was: { host: "codex" }, to: null }]); });
    await waitFor(() => { expect(screen.getByRole("group", { name: "Judges" })).toHaveFocus(); });
  });

  it("names a way of judging that finds nobody and an item's unknown repository before the start", async () => {
    plan = { ...plan, repositories: ["api", "web"], items: [item({ repositories: ["api", "gone"], competition: competitionOf({ strategy: null, unworkable: { kind: "unknown", words: "by coin toss" } }) })] };
    start();
    const [judging, repositories] = await screen.findAllByTestId("plan-problem");
    if (judging === undefined || repositories === undefined) throw new Error("two problems are expected");
    expect(judging).toHaveTextContent("by coin toss");
    await userEvent.click(within(repositories).getByRole("button", { name: /^Choose another/ }));
    await userEvent.click(await screen.findByRole("checkbox", { name: /^gone/ }));
    await waitFor(() => { expect(written()).toEqual([{ op: "repositories", item: "r1ad", names: ["api"] }]); });
  });

  it("asks who would work as the start is asked for, so the window says what the start does", async () => {
    plan = { ...plan, assigned: { ...plan.assigned, builder: 1 }, team: { coordinator: { host: "claude", model: "opus" }, onlyDirects: false, builders: null, commits: { value: "builders", source: "built-in" } } };
    agents = [planAgent("coordinator", "claude", { model: own("opus") })];
    askedAgents = [planAgent("coordinator", "codex", { model: { value: "gpt-5", from: "command" }, problems: [{ kind: "no-plugin", from: "command", host: "codex", why: "codex has no Nightshift plugin" }] })];
    start();
    await userEvent.click(await screen.findByRole("button", { name: "Start this plan" }));
    const dialog = await screen.findByTestId("start-dialog");
    await choose(dialog, "Coordinator's agent and model", "codex · gpt-5");
    expect(await within(dialog).findByTestId("plan-problem")).toHaveTextContent("codex has no Nightshift plugin");
    await userEvent.click(within(dialog).getByRole("button", { name: "Show each agent" }));
    expect(within(dialog).getByTestId("roster-agent")).toHaveTextContent("codex · gpt-5");
  });

  it("keeps a character when a conversation changes only the model, and reads a character by its id", async () => {
    plan = { ...plan, items: [item({ builder: { host: "claude", model: "opus", character: ADA, skills: [{ ...PDF, on: false }] } })] };
    const catalog = start();
    await screen.findByTestId("plan-item");
    await waitFor(async () => { expect((await catalog.execute(clickCall(PLAN_ACTIONS.work, { projectId: "p1", planKey: "tides" }))).result).toMatchObject({ models: { codex: [{ model: "gpt-5" }] } }); });
    const named = { projectId: "p1", planKey: "tides", item: "r1ad" };
    await catalog.execute(clickCall(PLAN_ACTIONS.assign, { ...named, builder: "codex model gpt-5" }));
    await catalog.execute(clickCall(PLAN_ACTIONS.assign, { ...named, review: [{ host: "claude", character: "k3x9" }], reviewing: null, reviewRounds: null, reviewMessage: null }));
    expect(written()).toEqual([
      { builder: { host: "codex", model: "gpt-5", character: ADA, skills: [{ ...PDF, on: false }] } },
      { review: [{ host: "claude", character: ADA }], reviewing: null, reviewRounds: null, reviewMessage: null },
    ]);
    expect((await catalog.execute(clickCall(PLAN_ACTIONS.assign, { ...named, builder: { character: "nope" } }))).detail).toContain("Ada");
  });

  it("narrows an item to some of the project's repositories, and back to all of them", async () => {
    plan = { ...plan, repositories: ["api", "web"], items: [item()] };
    start();
    const works = await screen.findByTestId("item-repositories");
    expect(works).toHaveTextContent("every repository");
    await userEvent.click(within(works).getByRole("button", { name: /^Change/ }));
    await userEvent.click(within(works).getByRole("checkbox", { name: "web" }));
    await waitFor(() => { expect(written()).toEqual([{ op: "repositories", item: "r1ad", names: ["api"] }]); });
  });
});
