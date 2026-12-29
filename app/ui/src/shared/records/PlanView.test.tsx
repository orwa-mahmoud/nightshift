import type { Plan } from "@contracts/plans";
import { ITEM_STATES } from "@contracts/plans";
import { screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { overviewOf } from "../../../test/agents";
import { stubFetch } from "../../../test/fetch-stub";
import { NO_PARTS, NO_ROLES, NOTHING_LACKS } from "../../../test/plans";
import { renderWithProviders } from "../../../test/render";
import { PlanView } from "./PlanView";

const PLAN: Plan = {
  key: "draft",
  path: ".nightshift/staging/plans/draft.md",
  name: "First draft",
  updated: null, contract: "# Punch List",
  gates: [],
  roles: NO_ROLES,
  items: [{ id: "aa11", number: 1, title: "Read the list.", body: "", state: ITEM_STATES.open, builder: { host: "codex", character: { id: "ada1", name: "Ada" } }, review: [], reviewing: null, reviewRounds: null, reviewMessage: null, fallback: [], competition: null, ...NO_PARTS, priority: null }],
  record: null,
  ...NOTHING_LACKS,
};

const show = (plain: boolean) => {
  stubFetch(({ url }) => Response.json(url === "/api/settings" ? { settings: { characters: { plain } }, hasOwnBackground: false } : overviewOf([])));
  renderWithProviders(<PlanView plan={PLAN} />);
};

describe("a plan read as a record", () => {
  afterEach(() => vi.unstubAllGlobals());

  it("names who the agent of an item acts as", async () => {
    show(false);
    expect(await screen.findByTestId("plan-item-line")).toHaveTextContent(/codex.*Ada/i);
  });

  it("leaves the character out in plain view", async () => {
    show(true);
    await waitFor(() => { expect(screen.getByTestId("plan-item-line")).not.toHaveTextContent("Ada"); });
    expect(screen.getByTestId("plan-item-line")).toHaveTextContent(/codex/i);
  });
});
