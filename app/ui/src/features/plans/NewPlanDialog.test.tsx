import { ACTION_KINDS, NO_ARGUMENTS } from "@contracts/catalog";
import type { PlanTemplate } from "@contracts/plans";
import { useAction } from "@shared/catalog/context";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { agentOf } from "../../../test/agents";
import { stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { PLAN_ACTIONS } from "./action-keys";
import { NewPlanDialog } from "./NewPlanDialog";

const entry = (key: string, title: string, inUse = false): PlanTemplate => ({ key, title, text: `## ${title}\n`, inUse });
const CONTRACTS = [entry("lenient", "Lenient — a quick pass"), entry("recommended", "Recommended — work to completion", true)];
const ITEMS = [entry("recommended", "Recommended — a title and what the person wants", true)];

/** The action a plan is created by, as it answers. */
const Creates = ({ made }: Readonly<{ made: (args: Readonly<Record<string, unknown>>) => void }>) => {
  useAction(() => ({ descriptor: { key: PLAN_ACTIONS.create, kind: ACTION_KINDS.write, description: "Create a plan.", arguments: NO_ARGUMENTS, jsonSchema: { type: "object" } }, run: (args) => { made(args); return { planKey: "tide-lights" }; } }), []);
  return null;
};

/** The skills there are to choose from: one of the person's own, and the one Nightshift ships. */
const SKILLS = {
  sources: [{ id: "personal", name: "", kind: "personal", path: "/app/skills", state: "ready", problem: null }, { id: "nightshift", name: "Nightshift", kind: "shipped", path: "/plugin/skills", state: "ready", problem: null }],
  skills: [
    { source: "personal", key: "ask-first", description: "Ask before planning.", folder: "/app/skills/ask-first", origin: null },
    { source: "nightshift", key: "brainstorm", description: "Work an idea out.", folder: "/plugin/skills/brainstorm", origin: null },
  ],
  problems: [],
};
const CLAUDE = agentOf("claude", [], { title: "Claude Code" });
const PLANS_ITSELF = { ...CLAUDE, capabilities: { ...CLAUDE.capabilities, chatPlanMode: true } };

const start = (contracts: readonly PlanTemplate[], agent = PLANS_ITSELF) => {
  const told = { onStart: vi.fn(), onCreated: vi.fn(), onFind: vi.fn(), made: vi.fn() };
  renderWithProviders(
    <>
      <Creates made={told.made} />
      <NewPlanDialog projectId="p1" onClose={vi.fn()} contracts={contracts} items={ITEMS} agent={agent} onStart={told.onStart} onFind={told.onFind} onCreated={told.onCreated} busy={false} failure={null} />
    </>,
  );
  return told;
};

describe("NewPlanDialog", () => {
  beforeEach(() => { stubFetch(({ url }) => url === "/api/skills" ? Response.json(SKILLS) : Response.json({ plans: [{ key: "harbor-walk", name: "Harbor walk", items: [] }] })); });
  afterEach(() => vi.unstubAllGlobals());

  it("starts with an agent on what is picked, and asks nothing of a catalog with one entry", async () => {
    const { onStart } = start(CONTRACTS);
    const dialog = await screen.findByTestId("new-plan-dialog");
    expect(within(dialog).getByRole("combobox", { name: "Plan contract" })).toHaveValue("Recommended — work to completion");
    expect(within(dialog).queryByRole("combobox", { name: "Plan item template" })).toBeNull();
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Plan contract" }));
    await userEvent.click(await screen.findByRole("option", { name: "Lenient — a quick pass" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Start the conversation" }));
    expect(onStart).toHaveBeenLastCalledWith({ contract: "lenient", itemTemplate: "recommended", profile: null }, { planMode: false, skills: [] });
  });

  it("starts the conversation the way the person chose to plan", async () => {
    const { onStart } = start(ITEMS);
    const dialog = await screen.findByTestId("new-plan-dialog");
    await userEvent.click(await within(dialog).findByRole("switch", { name: /^Brainstorm first/ }));
    await userEvent.click(within(dialog).getByRole("switch", { name: /^Plan mode/ }));
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Add a skill" }));
    await userEvent.click(await screen.findByRole("option", { name: "ask-first — Ask before planning." }));
    expect(within(dialog).getByTestId("planning-skill")).toHaveTextContent("ask-first");
    await userEvent.click(within(dialog).getByRole("button", { name: "Start the conversation" }));
    expect(onStart).toHaveBeenCalledWith(null, { planMode: true, skills: [{ source: "nightshift", key: "brainstorm" }, { source: "personal", key: "ask-first" }] });
  });

  it("offers no plan mode with an agent that has none, and says so", async () => {
    start(ITEMS, CLAUDE);
    const dialog = await screen.findByTestId("new-plan-dialog");
    expect(within(dialog).getByRole("switch", { name: /^Plan mode/ })).toBeDisabled();
    expect(within(dialog).getByText("Claude Code has no plan mode the app can turn on.")).toBeInTheDocument();
  });

  it("creates a plan from its name alone and hands on the plan it made", async () => {
    const { made, onCreated } = start(ITEMS);
    const dialog = await screen.findByTestId("new-plan-dialog");
    expect(within(dialog).getByRole("button", { name: "Create the plan" })).toBeDisabled();
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Name of the plan" }), " Tide lights {Enter}");
    await waitFor(() => { expect(onCreated).toHaveBeenCalledWith("tide-lights"); });
    expect(made).toHaveBeenCalledWith({ projectId: "p1", name: "Tide lights" });
  });

  it("asks an agent to find work for one hour at the least", async () => {
    const { onFind } = start(ITEMS);
    const hours = await screen.findByRole("textbox", { name: "For how many hours" });
    await userEvent.type(hours, "0{Enter}");
    expect(onFind).not.toHaveBeenCalled();
    await userEvent.clear(hours);
    await userEvent.type(hours, "3{Enter}");
    expect(onFind).toHaveBeenCalledWith({ sought: "anything", hours: 3 });
  });

  it("does not take a waiting plan's name for a new one", async () => {
    const { made } = start(ITEMS);
    const dialog = await screen.findByTestId("new-plan-dialog");
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Name of the plan" }), "harbor Walk{Enter}");
    expect(await within(dialog).findByText("A plan with this name is waiting already. Give this one another name.")).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Create the plan" })).toBeDisabled();
    expect(made).not.toHaveBeenCalled();
  });
});
