import { EVENT_TYPES } from "@contracts/events";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, render } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { QUERY_KEYS } from "@core/constants";
import { LiveUpdates } from "./LiveUpdates";

const heard: ((event: unknown) => void)[] = [];
vi.mock("@shared/api/use-app-events", () => ({ useAppEvents: (listener: (event: unknown) => void) => { heard.push(listener); }, useAppStreamOpened: () => undefined }));

/** Which of `keys` the screens read again after `event`. */
const readAgain = (keys: readonly (readonly unknown[])[], event: unknown) => {
  const client = new QueryClient();
  for (const key of keys) client.setQueryData(key, { held: true });
  render(
    <QueryClientProvider client={client}>
      <LiveUpdates />
    </QueryClientProvider>,
  );
  act(() => { heard.at(-1)?.(event); });
  return keys.filter((key) => client.getQueryState(key)?.isInvalidated === true);
};

describe("live updates", () => {
  afterEach(() => { heard.length = 0; });

  it("refreshes what reads a project's records when they change, and leaves the agents and the settings", () => {
    const records = [QUERY_KEYS.shifts("p1"), QUERY_KEYS.decisions("p1")];
    const others = [QUERY_KEYS.agents, QUERY_KEYS.agent("cursor"), QUERY_KEYS.settings, QUERY_KEYS.plugin];
    const event = { type: EVENT_TYPES.recordsChanged, projectId: "p1", paths: ["shifts/a/items/01-one-a1a1.md"], at: "2026-12-15T00:00:00Z" };
    expect(readAgain([...records, ...others], event)).toEqual(records);
  });

  it("refreshes the conversations with the list, since one can be in another project by then", () => {
    const listing = [QUERY_KEYS.projects, QUERY_KEYS.folders("/work"), QUERY_KEYS.chatSessions];
    expect(readAgain([...listing, QUERY_KEYS.settings], { type: EVENT_TYPES.projectsChanged, at: "2026-12-15T00:00:00Z" })).toEqual(listing);
  });

  it("refreshes the list when a conversation stands otherwise, whichever is open, and not what each one said", () => {
    const event = { type: EVENT_TYPES.chat, sessionId: "s1", event: { kind: "state", state: "idle" }, seq: null, turn: null, at: "2026-12-15T00:00:00Z" };
    expect(readAgain([QUERY_KEYS.chatSessions, QUERY_KEYS.chatSession("s2"), QUERY_KEYS.settings], event)).toEqual([QUERY_KEYS.chatSessions]);
  });

  it("refreshes the characters, the skills and what names a character when one changes outside the page", () => {
    const naming = [QUERY_KEYS.characters, QUERY_KEYS.skills, QUERY_KEYS.chatSessions, QUERY_KEYS.council("c1"), QUERY_KEYS.planAgents("p1", "plan", "")];
    const event = { type: EVENT_TYPES.charactersChanged, at: "2026-12-15T00:00:00Z" };
    expect(readAgain([...naming, QUERY_KEYS.shifts("p1")], event)).toEqual(naming);
  });
});
