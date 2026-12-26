import type { ChatSessionSummary } from "@contracts/chat";
import { describe, expect, it } from "vitest";
import { agentOf } from "../../../test/agents";
import { NOTHING_CHOSEN, startingChoice } from "./session-choice";

const spoken = (host: string, model: string | null, createdAt: string): ChatSessionSummary => ({ id: `${host}-${createdAt}`, host, connection: null, model, effort: null, purpose: "assistant", projectId: null, shiftId: null, title: "", state: "idle", askBefore: "writes", planMode: false, skills: [], createdAt, character: { character: null, from: null } });

describe("what a new conversation starts on", () => {
  const before = spoken("claude", null, "2026-12-15T10:00:00Z");
  const last = spoken("cursor", "grok-4.7-high", "2026-12-16T10:00:00Z");

  it("is the agent and model spoken with last", () => {
    expect(startingChoice([before, last], [agentOf("claude"), agentOf("cursor")])).toEqual({ host: "cursor", connection: null, model: "grok-4.7-high", effort: null });
  });

  it("is left open when that agent is gone, or nothing was said yet", () => {
    expect(startingChoice([before, last], [agentOf("claude"), agentOf("cursor", [], { installed: false })])).toEqual(NOTHING_CHOSEN);
    expect(startingChoice([], [agentOf("claude")])).toEqual(NOTHING_CHOSEN);
  });
});
