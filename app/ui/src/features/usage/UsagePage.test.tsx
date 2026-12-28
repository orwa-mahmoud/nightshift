import type { UsageOverview } from "@contracts/history";
import { MINUTE_MS, SECOND_MS } from "@core/time";
import { act, waitFor } from "@testing-library/react";
import { createMemoryRouter, RouterProvider } from "react-router";
import { afterEach, describe, expect, it, vi } from "vitest";
import { stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { UsagePage } from "./UsagePage";

const totals = { workingSeconds: 0, pausedSeconds: 0, pauses: [], input: 0, cacheWrite: 0, cacheRead: 0, output: 0, reasoning: 0 };
const USAGE = { total: totals, byProject: [], byShift: [], byModel: [], byTeammate: [], models: [], projects: [], teammates: [] } as unknown as UsageOverview;

describe("the usage page", () => {
  afterEach(() => {
    vi.useRealTimers();
    vi.unstubAllGlobals();
  });

  it("asks for the new day once midnight passes while today's usage is open", async () => {
    vi.useFakeTimers({ toFake: ["Date", "setInterval", "clearInterval"], now: new Date(2026, 11, 24, 23, 59, 30) });
    const asked: (string | null)[] = [];
    stubFetch(({ url }) => {
      if (!url.startsWith("/api/usage")) return Response.json({ listPath: "/list", projects: [] });
      asked.push(new URL(url, "http://app.test").searchParams.get("from"));
      return Response.json(USAGE);
    });
    renderWithProviders(<RouterProvider router={createMemoryRouter([{ path: "/", element: <UsagePage /> }], { initialEntries: ["/?period=today"] })} />);
    const midnight = (day: number) => String(new Date(2026, 11, day).getTime() / SECOND_MS);
    await waitFor(() => { expect(asked).toEqual([midnight(24)]); });
    act(() => { vi.advanceTimersByTime(MINUTE_MS); });
    await waitFor(() => { expect(asked).toEqual([midnight(24), midnight(25)]); });
  });
});
