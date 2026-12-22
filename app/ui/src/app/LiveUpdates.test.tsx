import { EVENT_TYPES } from "@contracts/events";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, render } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { QUERY_KEYS } from "@core/constants";
import { LiveUpdates } from "./LiveUpdates";

const heard: ((event: unknown) => void)[] = [];
vi.mock("@shared/api/use-app-events", () => ({ useAppEvents: (listener: (event: unknown) => void) => { heard.push(listener); }, useAppStreamOpened: () => undefined }));

describe("live updates", () => {
  afterEach(() => { heard.length = 0; });

  it("refreshes what reads a project's records when they change, and leaves the agents and the settings", () => {
    const client = new QueryClient();
    const keys = [QUERY_KEYS.shifts("p1"), QUERY_KEYS.decisions("p1"), QUERY_KEYS.agents, QUERY_KEYS.agent("cursor"), QUERY_KEYS.settings, QUERY_KEYS.plugin];
    for (const key of keys) client.setQueryData(key, { held: true });
    render(
      <QueryClientProvider client={client}>
        <LiveUpdates />
      </QueryClientProvider>,
    );
    act(() => { heard.at(-1)?.({ type: EVENT_TYPES.recordsChanged, projectId: "p1", paths: ["shifts/a/punch-list.md"], at: "2026-12-15T00:00:00Z" }); });
    const stale = keys.filter((key) => client.getQueryState(key)?.isInvalidated === true);
    expect(stale).toEqual([QUERY_KEYS.shifts("p1"), QUERY_KEYS.decisions("p1")]);
  });
});
