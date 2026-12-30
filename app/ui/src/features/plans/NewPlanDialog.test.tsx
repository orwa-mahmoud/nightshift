import type { CatalogEntry, CatalogsResponse } from "@contracts/catalogs";
import { ACTION_KINDS, NO_ARGUMENTS } from "@contracts/catalog";
import type { PlanProfile, PlanTemplate } from "@contracts/plans";
import { useAction } from "@shared/catalog/context";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { NO_PERMISSIONS, stubFetch } from "../../../test/fetch-stub";
import { profileOf } from "../../../test/plans";
import { renderWithProviders } from "../../../test/render";
import { PLAN_ACTIONS } from "./action-keys";
import { NewPlanDialog } from "./NewPlanDialog";

const entry = (key: string, title: string, inUse = false): PlanTemplate => ({ key, title, text: `## ${title}\n`, inUse });
const CONTRACTS = [entry("lenient", "Lenient — a quick pass"), entry("recommended", "Recommended — work to completion", true)];
const ITEMS = [entry("recommended", "Recommended — a title and what the person wants", true)];

const PROFILES: readonly PlanProfile[] = [
  profileOf("recommended", "Recommended", { inUse: true }),
  profileOf("no-push", "No push"),
];

const ready = (key: string, title: string, ending: string, hiddenFor: CatalogEntry["hiddenFor"] = []): CatalogEntry => ({ key, title, description: "", when: "", facts: [{ name: "ending", value: ending }], source: "shipped", sourceLabel: null, forAll: true, replaced: [], hiddenFor, location: "" });
/** The ready shifts there are: one ends when it is done, one with its hours, and one is hidden. */
const READY_SHIFTS: CatalogsResponse = {
  catalogs: [{
    name: "shifts", factNames: ["ending"], ordered: false, ready: true, problems: [],
    groups: [{ key: "quality", title: "Quality", description: "", source: "shipped", heldBy: ["shipped"], hiddenFor: [] }],
    entries: [ready("quality/dead-code", "Dead code", "finite"), ready("quality/coverage", "Coverage", "open-ended"), ready("quality/old", "Hidden", "finite", ["me"])],
  }],
};

/** The action a plan is created by, as it answers. */
const Creates = ({ made }: Readonly<{ made: (args: Readonly<Record<string, unknown>>) => void }>) => {
  useAction(() => ({ descriptor: { key: PLAN_ACTIONS.create, kind: ACTION_KINDS.write, description: "Create a plan.", arguments: NO_ARGUMENTS, jsonSchema: { type: "object" } }, run: (args) => { made(args); return { planKey: "tide-lights" }; } }), []);
  return null;
};

/** The skills there are to choose from: one of the person's own, and one of a library. */
const SKILLS = {
  sources: [{ id: "personal", name: "", kind: "personal", path: "/app/skills", state: "ready", problem: null }, { id: "team", name: "Team", kind: "library", path: "/team/skills", state: "ready", problem: null }],
  skills: [
    { source: "personal", key: "ask-first", description: "Ask before planning.", folder: "/app/skills/ask-first", origin: null },
    { source: "team", key: "draw", description: "Draw the flow.", folder: "/team/skills/draw", origin: null },
  ],
  problems: [],
};

const start = (contracts: readonly PlanTemplate[], profiles: readonly PlanProfile[] = []) => {
  const told = { onStart: vi.fn(), onCreated: vi.fn(), onFind: vi.fn(), made: vi.fn() };
  renderWithProviders(
    <>
      <Creates made={told.made} />
      <NewPlanDialog projectId="p1" onClose={vi.fn()} contracts={contracts} items={ITEMS} profiles={profiles} onStart={told.onStart} onFind={told.onFind} onCreated={told.onCreated} busy={false} failure={null} />
    </>,
  );
  return told;
};

const choose = (way: string) => userEvent.click(screen.getByRole("radio", { name: way }));

describe("NewPlanDialog", () => {
  beforeEach(() => {
    stubFetch(({ url }) => {
      if (url === "/api/skills") return Response.json(SKILLS);
      if (url.endsWith("/catalogs")) return Response.json(READY_SHIFTS);
      if (url.includes("/permissions")) return Response.json(NO_PERMISSIONS);
      return Response.json({ plans: [{ key: "harbor-walk", name: "Harbor walk", items: [] }] });
    });
  });
  afterEach(() => vi.unstubAllGlobals());

  it("starts with an agent on what is picked, and asks nothing of a catalog with one entry", async () => {
    const { onStart } = start(CONTRACTS);
    const dialog = await screen.findByTestId("new-plan-dialog");
    expect(within(dialog).getByRole("combobox", { name: "Plan contract" })).toHaveValue("Recommended — work to completion");
    expect(within(dialog).queryByRole("combobox", { name: "Plan item template" })).toBeNull();
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Plan contract" }));
    await userEvent.click(await screen.findByRole("option", { name: "Lenient — a quick pass" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Start the conversation" }));
    expect(onStart).toHaveBeenLastCalledWith({ contract: "lenient", itemTemplate: "recommended", profile: null }, []);
  });

  it("starts the conversation with the skills the person chose", async () => {
    const { onStart } = start(ITEMS);
    const dialog = await screen.findByTestId("new-plan-dialog");
    for (const name of ["draw — Draw the flow.", "ask-first — Ask before planning."]) {
      await userEvent.click(await within(dialog).findByRole("combobox", { name: "Add a skill" }));
      await userEvent.click(await screen.findByRole("option", { name }));
    }
    expect(within(dialog).getAllByTestId("chosen-skill").map((row) => row.dataset.key)).toEqual(["draw", "ask-first"]);
    await userEvent.click(within(dialog).getByRole("button", { name: "Start the conversation" }));
    expect(onStart).toHaveBeenCalledWith(null, [{ source: "team", key: "draw" }, { source: "personal", key: "ask-first" }]);
  });

  it("says what the chosen profile brings, and when it sets nothing on the plan", async () => {
    start(ITEMS, [profileOf("house", "House", { inUse: true, skills: [{ source: "team", key: "draw" }], evidence: "none" }), profileOf("quiet", "Quiet", { forPlan: false })]);
    const dialog = await screen.findByTestId("new-plan-dialog");
    expect(within(dialog).getByTestId("profile-skills")).toHaveTextContent("draw");
    expect(within(dialog).getByTestId("profile-answers")).toHaveTextContent("evidence");
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Profile" }));
    await userEvent.click(await screen.findByRole("option", { name: "Quiet" }));
    expect(within(dialog).getByTestId("profile-shift-only")).toBeVisible();
    expect(within(dialog).queryByTestId("profile-skills")).toBeNull();
  });

  it("creates a plan from its name alone and hands on the plan it made", async () => {
    const { made, onCreated } = start(ITEMS);
    const dialog = await screen.findByTestId("new-plan-dialog");
    await choose("Write it yourself");
    expect(within(dialog).getByRole("button", { name: "Create the plan" })).toBeDisabled();
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Name of the plan" }), " Tide lights {Enter}");
    await waitFor(() => { expect(onCreated).toHaveBeenCalledWith("tide-lights"); });
    expect(made).toHaveBeenCalledWith({ projectId: "p1", name: "Tide lights" });
  });

  it.each([
    ["the project's own profile, named to nobody", "Recommended", null],
    ["another profile, by its key", "No push", "no-push"],
  ])("creates a plan on %s", async (_, picked, profile) => {
    const { made } = start(ITEMS, PROFILES);
    const dialog = await screen.findByTestId("new-plan-dialog");
    await choose("Write it yourself");
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Profile" }));
    await userEvent.click(await screen.findByRole("option", { name: picked }));
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Name of the plan" }), "Tide lights");
    await userEvent.click(within(dialog).getByRole("button", { name: "Create the plan" }));
    await waitFor(() => { expect(made).toHaveBeenCalledWith({ projectId: "p1", name: "Tide lights", contract: "recommended", itemTemplate: "recommended", profile }); });
  });

  it("asks an agent to find work for one hour at the least", async () => {
    const { onFind } = start(ITEMS);
    await screen.findByTestId("new-plan-dialog");
    await choose("Let an agent find the work");
    const hours = await screen.findByRole("textbox", { name: "For how many hours" });
    await userEvent.type(hours, "0{Enter}");
    expect(onFind).not.toHaveBeenCalled();
    await userEvent.clear(hours);
    await userEvent.type(hours, "3{Enter}");
    expect(onFind).toHaveBeenCalledWith({ sought: "anything", ready: [], hours: 3, profile: null, skills: [] });
  });

  it("hands on the ready shifts and the profile picked, and asks for hours only when a shift has no end of its own", async () => {
    const { onFind } = start(ITEMS, PROFILES);
    const dialog = await screen.findByTestId("new-plan-dialog");
    const go = () => within(dialog).getByRole("button", { name: "Find the work" });
    const pick = async (field: string, option: RegExp) => {
      await userEvent.click(await within(dialog).findByRole("combobox", { name: field }));
      await userEvent.click(await screen.findByRole("option", { name: option }));
    };
    await choose("Let an agent find the work");
    await userEvent.click(within(dialog).getByRole("radio", { name: "Ready shifts I pick" }));
    expect(go()).toBeDisabled();
    await waitFor(() => { expect(within(dialog).getByRole("combobox", { name: "Ready shifts" })).toBeEnabled(); });
    await pick("Ready shifts", /Dead code/);
    expect(go()).toBeEnabled();
    await userEvent.click(await screen.findByRole("option", { name: /Coverage/ }));
    expect(go()).toBeDisabled();
    expect(screen.queryByRole("option", { name: /Hidden/ })).toBeNull();
    await userEvent.type(within(dialog).getByRole("textbox", { name: "For how many hours" }), "4");
    await pick("Profile", /No push/);
    await userEvent.click(go());
    expect(onFind).toHaveBeenCalledWith({ sought: "ready", ready: ["quality/dead-code", "quality/coverage"], hours: 4, profile: "no-push", skills: [] });
  });

  it("does not take a waiting plan's name for a new one", async () => {
    const { made } = start(ITEMS);
    const dialog = await screen.findByTestId("new-plan-dialog");
    await choose("Write it yourself");
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Name of the plan" }), "harbor Walk{Enter}");
    expect(await within(dialog).findByText("A plan with this name is waiting already. Give this one another name.")).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Create the plan" })).toBeDisabled();
    expect(made).not.toHaveBeenCalled();
  });
});
