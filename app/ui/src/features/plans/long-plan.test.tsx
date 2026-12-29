import type { Plan } from "@contracts/plans";
import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { createMemoryRouter, RouterProvider } from "react-router";
import { expect, it, vi } from "vitest";
import { agentOf, overviewOf } from "../../../test/agents";
import { NO_CATALOGS, NO_LABELS, stubFetch } from "../../../test/fetch-stub";
import { NO_PARTS, NO_ROLES, NO_WORK, NOTHING_LACKS } from "../../../test/plans";
import { renderWithProviders } from "../../../test/render";
import * as titles from "@shared/items/item-title";
import { PlanPage } from "./PlanPage";

vi.mock("@shared/items/item-title", { spy: true });

const COUNT = 30;
const PLAN: Plan = {
  key: "alpha", name: "Alpha", path: ".nightshift/staging/plans/alpha.md", updated: null, contract: "# Alpha\n", gates: [], roles: NO_ROLES, record: null, ...NOTHING_LACKS,
  items: Array.from({ length: COUNT }, (_, index) => ({ id: `i${String(index)}`, number: index + 1, title: `Item ${String(index)}`, body: "", state: "open", builder: null, review: [], reviewing: null, reviewRounds: null, reviewMessage: null, fallback: [], competition: null, ...NO_PARTS, priority: null })),
};
const SEAT = { host: "", model: "", effort: "" };

it("leaves the items of a long plan as they stand when a form opens beside them", async () => {
  const answers: Readonly<Record<string, unknown>> = {
    "/api/projects": { listPath: "/list", projects: [{ id: "p1", name: "harbor", path: "/work/harbor", state: "ready" }] },
    "/api/agents": overviewOf(["claude"]),
    "/api/agents/claude": agentOf("claude", ["opus"]),
    "/api/settings": { settings: { models: { connections: {}, roles: {}, projects: {} } }, hasOwnBackground: false },
    "/api/projects/p1/labels": NO_LABELS,
    "/api/projects/p1/catalogs": NO_CATALOGS,
    "/api/projects/p1/plans/alpha": { plan: PLAN },
    "/api/projects/p1/plans/alpha/work": { work: NO_WORK },
    "/api/projects/p1/plans/alpha/agents": { agents: [], misread: [] },
    "/api/projects/p1/agent-defaults": { agents: { coordinator: SEAT, builder: SEAT, reviewer: SEAT } },
  };
  stubFetch(({ url }) => (url in answers ? Response.json(answers[url]) : new Response("{}", { status: 404 })));
  const router = createMemoryRouter([{ path: "/projects/:projectId/plans/:planKey", element: <PlanPage /> }], { initialEntries: ["/projects/p1/plans/alpha"] });
  renderWithProviders(<RouterProvider router={router} />);
  await waitFor(() => { expect(screen.getAllByTestId("plan-item")).toHaveLength(COUNT); });
  const drawn = vi.mocked(titles.numberedTitle).mock.calls;
  // The page's own answers have all come once nothing is drawn any more.
  await waitFor(async () => {
    const before = drawn.length;
    await new Promise((resolve) => { setTimeout(resolve, 100); });
    expect(drawn).toHaveLength(before);
  });
  const before = drawn.length;
  await userEvent.click(screen.getByRole("button", { name: "Add an item" }));
  expect(screen.getByRole("textbox", { name: "Title" })).toBeInTheDocument();
  expect(drawn).toHaveLength(before);
});
