import type { AgentInfo } from "@contracts/agents";
import { ITEM_STATES, type Plan } from "@contracts/plans";
import { AgentActions } from "@features/agents/AgentActions";
import { ActionCatalog } from "@shared/catalog/catalog";
import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { agentOf, overviewOf } from "../../test/agents";
import { stubFetch } from "../../test/fetch-stub";
import { NO_PARTS, NO_ROLES, NOTHING_LACKS, NO_WORK, planAgent } from "../../test/plans";
import { renderWithProviders } from "../../test/render";
import { AgentChecks } from "@features/plans/AgentChecks";
import { PlanInHandProvider } from "@features/plans/assignments/context";

const PLAN: Plan = {
  key: "tides", name: "Tides", path: null, updated: null, contract: "", gates: [], roles: NO_ROLES, record: null, ...NOTHING_LACKS,
  team: { coordinator: { host: "claude" }, onlyDirects: false, builders: null, commits: { value: "builders", source: "built-in" } },
  items: [{ id: "t1de", number: 1, title: "Note the tide.", body: "", state: ITEM_STATES.open, builder: { host: "antigravity", model: "hydrogen" }, review: [], reviewing: null, reviewRounds: null, reviewMessage: null, fallback: [], competition: null, priority: null, ...NO_PARTS }],
};

const AGENTS = [planAgent("coordinator", "claude"), planAgent("builder", "antigravity", { item: 1, model: { value: "hydrogen", from: "assignment" } })];

describe("whether a plan's agents can work", () => {
  afterEach(() => vi.unstubAllGlobals());

  it("says a sign-in it cannot read, asks nothing of the agent until the click, and then says what came back", async () => {
    let antigravity = agentOf("antigravity", ["hydrogen"], { connection: "none", signedIn: "unknown" });
    const tries: unknown[] = [];
    stubFetch(({ url, method, body }) => {
      if (method === "POST" && url === "/api/agents/antigravity/try") {
        tries.push(body);
        antigravity = { ...antigravity, lastTry: { answer: "out-of-usage", said: "Quota exceeded", model: "hydrogen", at: "2026-12-16T18:00:00Z" } } satisfies AgentInfo;
        return Response.json(antigravity);
      }
      if (url === "/api/agents") return Response.json(overviewOf(["claude", "antigravity"]));
      if (url === "/api/agents/claude") return Response.json(agentOf("claude"));
      if (url === "/api/agents/antigravity") return Response.json(antigravity);
      if (url.endsWith("/plans/tides/work")) return Response.json({ work: NO_WORK });
      return Response.json({});
    });
    renderWithProviders(<><AgentActions /><PlanInHandProvider value={{ projectId: "p1", plan: PLAN, agents: AGENTS, choices: { coordinator: [], builder: [], reviewer: [] } }}><AgentChecks projectId="p1" plan={PLAN} /></PlanInHandProvider></>, { catalog: new ActionCatalog() });
    const check = await screen.findByTestId("try-agent");
    expect(check).toHaveAttribute("data-standing", "unknown");
    expect(tries).toEqual([]);
    await userEvent.click(screen.getByRole("button", { name: "Try it" }));
    await waitFor(() => { expect(screen.getByTestId("try-agent")).toHaveAttribute("data-standing", "out-of-usage"); });
    expect(screen.getByTestId("try-agent")).toHaveTextContent("Quota exceeded");
    expect(tries).toEqual([{ model: "hydrogen" }]);
  });

  it("says which agents could not be tried, and why, when all of them are", async () => {
    stubFetch(({ url, method }) => {
      if (method === "POST" && url === "/api/agents/antigravity/try") return Response.json({ error: "ns-refused", said: "the agent is not in PATH" }, { status: 409 });
      if (method === "POST" && url === "/api/agents/claude/try") return Response.json(agentOf("claude"));
      if (url === "/api/agents") return Response.json(overviewOf(["claude", "antigravity"]));
      if (url === "/api/agents/claude") return Response.json(agentOf("claude"));
      if (url === "/api/agents/antigravity") return Response.json(agentOf("antigravity", ["hydrogen"]));
      if (url.endsWith("/plans/tides/work")) return Response.json({ work: NO_WORK });
      return Response.json({});
    });
    renderWithProviders(<><AgentActions /><PlanInHandProvider value={{ projectId: "p1", plan: PLAN, agents: AGENTS, choices: { coordinator: [], builder: [], reviewer: [] } }}><AgentChecks projectId="p1" plan={PLAN} all /></PlanInHandProvider></>, { catalog: new ActionCatalog() });
    await userEvent.click(await screen.findByRole("button", { name: "Try every agent this plan uses" }));
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent(/^antigravity: .*refused/i);
  });
});
