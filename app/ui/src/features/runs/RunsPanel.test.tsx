import type { RunSummary, RunsResponse } from "@contracts/runs";
import { RUN_PLACES, RUN_ROLES, RUN_STATES } from "@contracts/runs";
import { screen, within } from "@testing-library/react";
import { MemoryRouter } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { renderWithProviders } from "../../../test/render";
import { stubFetch } from "../../../test/fetch-stub";
import { RunsPanel } from "./RunsPanel";

const SHIFT: RunSummary = {
  id: "tidy-logs",
  place: RUN_PLACES.live,
  filedOn: null,
  role: RUN_ROLES.shift,
  parentId: null,
  itemId: null,
  state: RUN_STATES.ended,
  title: "Tidy the logs",
  open: 0,
  ticked: 2,
  stopped: 0,
  openItemId: null,
  tokens: { input: 500, cacheWrite: 0, cacheRead: 0, output: 200, reasoning: 0 },
  models: [{ host: "claude", model: "claude-opus-5-5" }],
  time: { workingSeconds: 1800, pausedSeconds: 0 },
};

const HELPER: RunSummary = {
  ...SHIFT,
  id: "tidy-logs-helper-t1dy",
  role: RUN_ROLES.helper,
  parentId: "tidy-logs",
  itemId: "t1dy",
  title: "Drop empty log lines.",
  models: [{ host: "cursor", model: "composer-2" }],
};

const REVIEW: RunSummary = { ...HELPER, id: "tidy-logs-review-t1dy", role: RUN_ROLES.review, title: "Review the dropped lines." };

describe("a project's runs", () => {
  beforeEach(() => {
    const listed: RunsResponse = { projectId: "p1", runs: [SHIFT, HELPER, REVIEW] };
    stubFetch(() => new Response(JSON.stringify(listed), { status: 200 }));
  });

  afterEach(() => vi.unstubAllGlobals());

  it("lists each shift once, and leaves its helpers and reviewers to the shift's own page", async () => {
    renderWithProviders(
      <MemoryRouter>
        <RunsPanel projectId="p1" />
      </MemoryRouter>,
    );
    const table = await screen.findByRole("table");
    expect(within(table).getByText("Tidy the logs")).toBeInTheDocument();
    expect(within(table).queryByText("Drop empty log lines.")).not.toBeInTheDocument();
    expect(within(table).queryByText("Review the dropped lines.")).not.toBeInTheDocument();
  });
});
