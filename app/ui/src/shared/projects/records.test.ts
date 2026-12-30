import { QUERY_KEYS } from "@core/constants";
import { QueryClient, QueryObserver } from "@tanstack/react-query";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { followRecords, HEALTH_PAUSE_MS, REFRESH_PAUSE_MS } from "./records";
import { projectsQuery } from "./use-projects";

const listed = (id: string) => ({ id, name: id, path: `/work/${id}`, state: "ready" });

/** A screen that shows `queryKey`: how often it read it, and what it shows now. */
const screen = (client: QueryClient, queryKey: readonly unknown[], read: () => Promise<unknown>) => {
  const queryFn = vi.fn(read);
  const observer = new QueryObserver(client, { queryKey, queryFn, staleTime: Infinity, retry: false });
  observer.subscribe(() => undefined);
  return { reads: () => queryFn.mock.calls.length, shown: () => observer.getCurrentResult().data };
};

describe("following the records of the listed projects", () => {
  let client: QueryClient;
  beforeEach(() => {
    vi.useFakeTimers();
    client = new QueryClient();
    client.setQueryData(projectsQuery.queryKey, { projects: [listed("one"), listed("two")] } as never);
  });
  afterEach(() => {
    client.clear();
    vi.useRealTimers();
  });

  it("shows the first change at once and the last one soon after, however many an agent writes", async () => {
    let written = 0;
    const shifts = screen(client, QUERY_KEYS.shifts("one"), () => Promise.resolve(written));
    await vi.advanceTimersByTimeAsync(0);
    const changed = followRecords(client);
    written = 1;
    changed("one");
    await vi.advanceTimersByTimeAsync(0);
    expect(shifts.shown()).toBe(1);
    for (written = 2; written < 12; written += 1) {
      changed("one");
      await vi.advanceTimersByTimeAsync(100);
    }
    written = 11;
    await vi.advanceTimersByTimeAsync(REFRESH_PAUSE_MS);
    expect(shifts.shown()).toBe(11);
    expect(shifts.reads()).toBe(3);
  });

  it("lets a slow read answer while changes keep coming", async () => {
    let answered = 0;
    const slowMs = REFRESH_PAUSE_MS * 2;
    const shifts = screen(client, QUERY_KEYS.shifts("one"), () => new Promise((resolve) => { setTimeout(() => { answered += 1; resolve(answered); }, slowMs); }));
    await vi.advanceTimersByTimeAsync(slowMs);
    const changed = followRecords(client);
    for (let past = 0; past < slowMs * 2; past += 500) {
      changed("one");
      await vi.advanceTimersByTimeAsync(500);
    }
    expect(shifts.shown()).toBeGreaterThan(1);
  });

  it("reads no decision again while a shift only goes on, and does once one of the changes was more", async () => {
    const shifts = screen(client, QUERY_KEYS.shifts("one"), () => Promise.resolve("shifts"));
    const decisions = screen(client, QUERY_KEYS.decisions("one"), () => Promise.resolve("decisions"));
    await vi.advanceTimersByTimeAsync(0);
    const changed = followRecords(client);
    changed("one", true);
    await vi.advanceTimersByTimeAsync(0);
    expect([shifts.reads(), decisions.reads()]).toEqual([2, 1]);
    changed("one", false);
    changed("one", true);
    await vi.advanceTimersByTimeAsync(REFRESH_PAUSE_MS);
    expect([shifts.reads(), decisions.reads()]).toEqual([3, 2]);
  });

  it("looks at a project's health at the first change, and again only after its longer pause", async () => {
    const health = screen(client, QUERY_KEYS.projectHealth("one"), () => Promise.resolve("health"));
    await vi.advanceTimersByTimeAsync(0);
    const changed = followRecords(client);
    for (let past = 0; past < HEALTH_PAUSE_MS - 1000; past += 1000) {
      changed("one", true);
      await vi.advanceTimersByTimeAsync(1000);
    }
    expect(health.reads()).toBe(2);
    await vi.advanceTimersByTimeAsync(1000);
    expect(health.reads()).toBe(3);
  });

  it("reads what shows the changed project, and what shows every project, never what shows another one alone", async () => {
    const own = screen(client, QUERY_KEYS.decisions("one"), () => Promise.resolve("own"));
    const all = screen(client, QUERY_KEYS.projectsOverview, () => Promise.resolve("all"));
    const other = screen(client, QUERY_KEYS.decisions("two"), () => Promise.resolve("other"));
    await vi.advanceTimersByTimeAsync(0);
    followRecords(client)("one");
    await vi.advanceTimersByTimeAsync(0);
    expect([own.reads(), all.reads(), other.reads()]).toEqual([2, 2, 1]);
  });
});
