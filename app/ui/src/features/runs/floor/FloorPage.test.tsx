import type { RunDetail } from "@contracts/runs";
import type { TimelineResponse } from "@contracts/timeline";
import { ActionCatalog } from "@shared/catalog/catalog";
import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { createMemoryRouter, RouterProvider } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { renderWithProviders } from "../../../../test/render";
import type { FloorState } from "./replay";

const shown: FloorState[] = [];

// jsdom has no WebGL: the scene is replaced by one that records what the page asks it to show.
vi.mock("./floor-scene", () => ({
  FloorScene: class {
    setStations(): void {}
    show(state: FloorState): void {
      shown.push(state);
    }
    repaint(): void {}
    dispose(): void {}
  },
}));

const { FloorPage } = await import("./FloorPage");

const RUN = {
  id: "2026-11-18~export-notes",
  place: "filed",
  filedOn: "2026-11-18",
  role: "shift",
  parentId: null,
  itemId: null,
  state: "ended",
  title: "Export notes to a folder",
  open: 0,
  ticked: 2,
  stopped: 0,
  openItemId: null,
  tokens: { input: 0, cacheWrite: 0, cacheRead: 0, output: 0, reasoning: 0 },
  models: [],
  time: { workingSeconds: 0, pausedSeconds: 0 },
  items: [
    { number: 1, id: "w1ex", title: "Write the folder export.", state: "ticked", receiptId: "01-write" },
    { number: 2, id: "n2co", title: "Keep the column heading.", state: "ticked", receiptId: null },
  ],
  receipts: [],
  evidence: [],
  snags: null,
  messages: null,
  shiftLog: null,
  helpers: [],
} satisfies RunDetail;

const moment = (time: string, kind: string, itemId: string | null = null, decisionId: string | null = null) => ({
  id: `${kind}:${time}`,
  kind,
  at: `2026-11-18T${time}:00+04:00`,
  itemId,
  decisionId,
  title: null,
});

const TIMELINE = {
  projectId: "p1",
  runId: RUN.id,
  events: [moment("06:00", "start"), moment("06:00", "item-started", "w1ex"), moment("07:10", "usage-limit"), moment("07:30", "revival", "n2co"), moment("08:30", "clock-out")],
} as TimelineResponse;

const json = (body: unknown) => new Response(JSON.stringify(body), { status: 200 });

describe("the shift floor", () => {
  beforeEach(() => {
    shown.length = 0;
    vi.stubGlobal(
      "fetch",
      vi.fn(async (input: RequestInfo | URL) => {
        const url = String(input);
        if (url.endsWith("/timeline")) return json(TIMELINE);
        if (url.endsWith("/decisions")) return json({ decisions: [] });
        if (url === "/api/projects") return json({ listPath: "/x", projects: [{ id: "p1", name: "harbor", path: "/work/harbor", state: "ready" }] });
        if (url.includes("/receipts/")) return json({ id: "01-write", itemId: "w1ex", path: "x", markdown: "# 1. Write the folder export.\\n\\nDone." });
        return json(RUN);
      }),
    );
  });

  afterEach(() => vi.unstubAllGlobals());

  const start = () => {
    const catalog = new ActionCatalog();
    const router = createMemoryRouter([{ path: "/projects/:projectId/runs/:runId/floor", element: <FloorPage /> }], { initialEntries: [`/projects/p1/runs/${RUN.id}/floor`] });
    renderWithProviders(<RouterProvider router={router} />, { catalog });
    return catalog;
  };

  it("lists the shift's moments, and shows the floor as it stood at the one clicked", async () => {
    start();
    expect(await screen.findAllByTestId("floor-moment")).toHaveLength(5);
    await userEvent.click(screen.getAllByTestId("floor-moment")[2] ?? document.body);
    await waitFor(() => expect(shown.at(-1)?.paused).toBe(true));
    expect(screen.getByText("Waiting out a usage limit")).toBeInTheDocument();
  });

  it("opens a station's receipt from the catalog, as a click on the station does", async () => {
    const catalog = start();
    await screen.findAllByTestId("floor-moment");
    await waitFor(() => expect(catalog.list().map((entry) => entry.key)).toContain("floor.station"));
    const receipt = await catalog.execute({ key: "floor.station", args: { itemId: "w1ex" }, idempotencyKey: "station" });
    expect(receipt.status).toBe("executed");
    expect(await screen.findByText("01-write")).toBeInTheDocument();
  });
});
