import type { ChatSessionSummary } from "@contracts/chat";
import { describe, expect, it } from "vitest";
import { agentOf, connectionOf } from "../../../test/agents";
import { NOTHING_CHOSEN, startingChoice } from "./session-choice";

const spoken = (host: string, model: string | null, createdAt: string): ChatSessionSummary => ({ id: `${host}-${createdAt}`, host, connection: null, model, effort: null, purpose: "assistant", projectId: null, shiftId: null, title: "", state: "idle", askBefore: "writes", skills: [], createdAt, character: { character: null, from: null } });

describe("what a new conversation starts on", () => {
  const before = spoken("claude", null, "2026-12-15T10:00:00Z");
  const last = spoken("cursor", "grok-4.7-high", "2026-12-16T10:00:00Z");

  it("is the agent and model spoken with last", () => {
    expect(startingChoice([before, last], [agentOf("claude"), agentOf("cursor")])).toEqual({ host: "cursor", connection: null, model: "grok-4.7-high", effort: null });
  });

  it("is the agent on its own defaults once the connection spoken on was removed", () => {
    const onKey = { ...last, connection: "work" };
    const cursor = (entry: "added" | "removed") => agentOf("cursor", [], { connections: [connectionOf("sign-in"), connectionOf("work", { entry })] });
    expect(startingChoice([onKey], [cursor("added")])).toEqual({ host: "cursor", connection: "work", model: "grok-4.7-high", effort: null });
    expect(startingChoice([onKey], [cursor("removed")])).toEqual({ ...NOTHING_CHOSEN, host: "cursor" });
    expect(startingChoice([onKey], [agentOf("cursor")])).toEqual({ ...NOTHING_CHOSEN, host: "cursor" });
  });

  it("is left open when that agent is gone, or nothing was said yet", () => {
    expect(startingChoice([before, last], [agentOf("claude"), agentOf("cursor", [], { installed: false })])).toEqual(NOTHING_CHOSEN);
    expect(startingChoice([], [agentOf("claude")])).toEqual(NOTHING_CHOSEN);
  });
});
