import type { PlanProfile, Plan } from "@contracts/plans";
import { ERROR_CODES, HTTP_STATUS } from "@contracts/api";
import { CHAT_PATHS } from "@contracts/chat";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { agentOf, overviewOf } from "../../../test/agents";
import { NO_PERMISSIONS, stubFetch } from "../../../test/fetch-stub";
import { NO_ROLES, NOTHING_LACKS } from "../../../test/plans";
import { renderWithProviders } from "../../../test/render";
import { SKILL_PATHS } from "@contracts/skills";
import { PlansPanel } from "./PlansPanel";

const PROJECT = "p1";

/** The one skill there is to choose. */
const SKILLS = {
  sources: [{ id: "personal", name: "", kind: "personal", path: "/app/skills", state: "ready", problem: null }],
  skills: [{ source: "personal", key: "ask-first", description: "Ask before planning.", folder: "/app/skills/ask-first", origin: null }],
  problems: [],
};

/** What the app sent to start a conversation, in order. */
let sent: unknown[];
let refused: boolean;
let templatesFail: boolean;
let profiles: readonly PlanProfile[];

const openWindow = async () => {
  renderWithProviders(<MemoryRouter><PlansPanel projectId={PROJECT} /></MemoryRouter>);
  await userEvent.click((await screen.findAllByRole("button", { name: "New plan" }))[0] ?? document.body);
  return within(await screen.findByTestId("new-plan-dialog"));
};

describe("the New plan window of a project", () => {
  beforeEach(() => {
    sent = [];
    refused = false;
    templatesFail = false;
    profiles = [];
    stubFetch(({ url, method, body }) => {
      if (url.startsWith(CHAT_PATHS.sessions)) {
        if (method !== "POST") return Response.json({ hosts: ["claude"], sessions: [] });
        sent.push(body);
        return refused ? Response.json({ error: ERROR_CODES.internal }, { status: HTTP_STATUS.internalError }) : Response.json({ id: "s1" });
      }
      if (url.endsWith("/plans")) return Response.json({ plans: [] });
      if (url.endsWith("/contract-templates")) return templatesFail ? Response.json({ error: ERROR_CODES.internal }, { status: HTTP_STATUS.internalError }) : Response.json({ contracts: [], items: [], profiles });
      if (url.endsWith("/api/agents")) return Response.json(overviewOf(["claude"]));
      if (url.endsWith("/api/agents/claude")) return Response.json(agentOf("claude"));
      if (url === SKILL_PATHS.skills) return Response.json(SKILLS);
      if (url.includes("/permissions")) return Response.json(NO_PERMISSIONS);
      return Response.json({});
    });
  });

  afterEach(() => vi.unstubAllGlobals());

  it("starts the conversation in the plan room with the chosen skill", async () => {
    const dialog = await openWindow();
    await userEvent.click(await dialog.findByRole("combobox", { name: "Add a skill" }));
    await userEvent.click(await screen.findByRole("option", { name: "ask-first — Ask before planning." }));
    await userEvent.click(dialog.getByRole("button", { name: "Start the conversation" }));
    await waitFor(() => { expect(sent).toHaveLength(2); });
    expect(sent[0]).toEqual({ host: "claude", purpose: "plan", projectId: PROJECT, skills: [{ source: "personal", key: "ask-first" }] });
    expect(sent[1]).toEqual({ text: expect.stringContaining("Open the plan room") as string });
    // The conversation has the skill for itself alone: what the agent is told to pass gives it to the shift.
    expect(sent[1]).toEqual({ text: expect.stringContaining(`--skills 'with "personal/ask-first"'`) as string });
  });

  it.each([
    ["Let the agent choose", /Hunt/],
    ["Quality only", /Quality/],
  ])("has an agent find the work for the hours given: %s", async (sought, skill) => {
    const dialog = await openWindow();
    await userEvent.click(dialog.getByRole("radio", { name: "Let an agent find the work" }));
    const find = dialog.getByRole("button", { name: "Find the work" });
    await userEvent.click(dialog.getByRole("radio", { name: sought }));
    expect(find).toBeDisabled();
    await userEvent.type(dialog.getByRole("textbox", { name: "For how many hours" }), "5");
    await userEvent.click(find);
    await waitFor(() => { expect(sent).toEqual([{ host: "claude", purpose: "plan", projectId: PROJECT }, { text: expect.stringMatching(skill) as string }]); });
    expect(sent[1]).toEqual({ text: expect.stringContaining("5") as string });
    await waitFor(() => { expect(screen.queryByTestId("new-plan-dialog")).toBeNull(); });
  });

  it("tells the agent to put the shift on the profile picked", async () => {
    profiles = [{ key: "recommended", title: "Recommended", inUse: true, contract: null, itemTemplate: null }, { key: "no-push", title: "No push", inUse: false, contract: null, itemTemplate: null }];
    const dialog = await openWindow();
    await userEvent.click(dialog.getByRole("radio", { name: "Let an agent find the work" }));
    await userEvent.type(dialog.getByRole("textbox", { name: "For how many hours" }), "5");
    await userEvent.click(dialog.getByRole("combobox", { name: "Profile" }));
    await userEvent.click(await screen.findByRole("option", { name: "No push" }));
    await userEvent.click(dialog.getByRole("button", { name: "Find the work" }));
    await waitFor(() => { expect(sent).toHaveLength(2); });
    expect(sent[1]).toEqual({ text: expect.stringContaining("ns set-rule plan.profile no-push --scope shift") as string });
  });

  it("gives the skills picked to the shift an agent puts together", async () => {
    const dialog = await openWindow();
    await userEvent.click(dialog.getByRole("radio", { name: "Let an agent find the work" }));
    await userEvent.click(await dialog.findByRole("combobox", { name: "Add a skill" }));
    await userEvent.click(await screen.findByRole("option", { name: "ask-first — Ask before planning." }));
    await userEvent.type(dialog.getByRole("textbox", { name: "For how many hours" }), "5");
    await userEvent.click(dialog.getByRole("button", { name: "Find the work" }));
    await waitFor(() => { expect(sent).toHaveLength(2); });
    expect(sent[0]).toMatchObject({ skills: [{ source: "personal", key: "ask-first" }] });
    expect(sent[1]).toEqual({ text: expect.stringContaining('`with "personal/ask-first"`') as string });
  });

  it("says that there is nothing to pick a plan's contract from when the catalogs cannot be read", async () => {
    templatesFail = true;
    const dialog = await openWindow();
    expect(await dialog.findByText(/could not be read, so a new plan takes the ones in use/)).toBeInTheDocument();
  });

  it("keeps the window open with the reason when the conversation does not start", async () => {
    refused = true;
    const dialog = await openWindow();
    await userEvent.click(dialog.getByRole("radio", { name: "Let an agent find the work" }));
    await userEvent.type(dialog.getByRole("textbox", { name: "For how many hours" }), "5");
    await userEvent.click(dialog.getByRole("button", { name: "Find the work" }));
    expect(await dialog.findAllByRole("alert")).toHaveLength(1);
  });
});

describe("the list of a project's plans", () => {
  const planOf = (name: string, created: string | null, updated: string | null): Plan => ({ key: name.toLowerCase(), name, path: null, updated, contract: "", gates: [], roles: NO_ROLES, items: [], record: null, ...NOTHING_LACKS, created });
  const PLANS = [planOf("Attic", "2026-12-01T09:00:00Z", "2026-12-22T09:00:00Z"), planOf("Bridge", null, null), planOf("Cellar", "2026-12-20T09:00:00Z", "2026-12-21T09:00:00Z")];

  beforeEach(() => {
    stubFetch(({ url }) => {
      if (url.endsWith("/plans")) return Response.json({ plans: PLANS });
      if (url.endsWith("/contract-templates")) return Response.json({ contracts: [], items: [], profiles: [] });
      return Response.json({});
    });
  });

  afterEach(() => vi.unstubAllGlobals());

  const names = () => screen.getAllByTestId("plan-card").map((card) => PLANS.find((plan) => card.textContent.includes(plan.name))?.name);

  it("opens with the newest plan first, and follows the order the person picks", async () => {
    renderWithProviders(<MemoryRouter><PlansPanel projectId={PROJECT} /></MemoryRouter>);
    expect((await screen.findAllByTestId("plan-card"))[0]).toHaveTextContent(/Created .*2026/);
    expect(names()).toEqual(["Cellar", "Attic", "Bridge"]);
    await userEvent.click(await screen.findByRole("button", { name: "Sort" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Name" }));
    await waitFor(() => { expect(names()).toEqual(["Attic", "Bridge", "Cellar"]); });
    // A time starts with the newest first, and a plan whose time is not known is last whichever way.
    await userEvent.click(screen.getByRole("button", { name: "Sort" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Updated" }));
    await waitFor(() => { expect(names()).toEqual(["Attic", "Cellar", "Bridge"]); });
    await userEvent.click(screen.getByRole("button", { name: "Sort" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Ascending" }));
    await waitFor(() => { expect(names()).toEqual(["Cellar", "Attic", "Bridge"]); });
  });
});
