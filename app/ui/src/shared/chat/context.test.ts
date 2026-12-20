import type { ChatEvent, KeptEvent } from "@contracts/chat";
import { SESSION_PURPOSES } from "@contracts/chat";
import { CONTEXT_THRESHOLDS } from "@contracts/settings";
import { describe, expect, it } from "vitest";
import { contextOf, NO_CONTEXT, RING_TONES, shareOf, sizeLabel, switchCheck, toneOf, WINDOW_SOURCES, windowFor } from "./context";

const kept = (events: readonly ChatEvent[]): KeptEvent[] => events.map((event, index) => ({ seq: index + 1, turn: 1, at: "2026-12-13 10:00", event }));
const report = (used: number | null, window: number | null = null, model: string | null = null): ChatEvent => ({ kind: "context", settled: true, used, window, model, parts: {} });

describe("how much room a conversation has left", () => {
  it("fills a quarter of the ring with 50,000 tokens on a 200,000-token model", () => {
    const window = windowFor(null, null, "claude-4-sonnet");
    expect(window).toEqual({ tokens: 200_000, source: WINDOW_SOURCES.table });
    expect(shareOf(50_000, window)).toBe(0.25);
    expect(toneOf(0.25, CONTEXT_THRESHOLDS)).toBe(RING_TONES.calm);
    expect(sizeLabel(200_000)).toBe("200k");
  });

  it("takes the person's own window first, then the host's report, then the table", () => {
    expect(windowFor(500_000, 400_000, "claude-4-sonnet")).toEqual({ tokens: 500_000, source: WINDOW_SOURCES.person });
    expect(windowFor(null, 400_000, "claude-4-sonnet")).toEqual({ tokens: 400_000, source: WINDOW_SOURCES.host });
    expect(windowFor(null, null, "gpt-5.4-mini-high")).toEqual({ tokens: 400_000, source: WINDOW_SOURCES.table });
  });

  it("shows no share for a model nobody names a window for", () => {
    const window = windowFor(null, null, "some-new-model");
    expect(window).toBeNull();
    expect(shareOf(50_000, window)).toBeNull();
    expect(toneOf(null, CONTEXT_THRESHOLDS)).toBe(RING_TONES.neutral);
    // A window with nothing reported in it yet is no share either.
    expect(shareOf(null, { tokens: 200_000, source: WINDOW_SOURCES.table })).toBeNull();
    expect(windowFor(null, null, null)).toBeNull();
  });

  it("turns amber and red at the person's thresholds", () => {
    expect(toneOf(0.59, CONTEXT_THRESHOLDS)).toBe(RING_TONES.calm);
    expect(toneOf(0.6, CONTEXT_THRESHOLDS)).toBe(RING_TONES.amber);
    expect(toneOf(0.8, CONTEXT_THRESHOLDS)).toBe(RING_TONES.red);
    expect(toneOf(1.3, CONTEXT_THRESHOLDS)).toBe(RING_TONES.red);
    expect(toneOf(0.5, { amber: 40, red: 90 })).toBe(RING_TONES.amber);
  });

  it("writes a window's size the short way", () => {
    expect([1_000_000, 1_050_000, 262_144, 400_000, 900].map(sizeLabel)).toEqual(["1M", "1.05M", "262.14k", "400k", "900"]);
  });

  it("lays each report over the one before and forgets what a change makes stale", () => {
    expect(contextOf([])).toEqual(NO_CONTEXT);
    const first: ChatEvent = { kind: "context", settled: true, used: 10_000, window: 200_000, model: "m", parts: { cache: 4_000, "session-total": 10_000 } };
    const later: ChatEvent = { kind: "context", settled: false, used: 50_000, window: null, model: null, parts: { "session-total": 60_000 } };
    expect(contextOf(kept([first, later]))).toEqual({ used: 50_000, hostWindow: 200_000, model: "m", parts: { cache: 4_000, "session-total": 60_000 } });
    // After a compaction the room in use is unknown until the host reports again.
    expect(contextOf(kept([first, { kind: "compaction", summary: "" }]))).toMatchObject({ used: null, hostWindow: 200_000 });
    expect(contextOf(kept([first, { kind: "compaction", summary: "" }, report(8_000)]))).toMatchObject({ used: 8_000, hostWindow: 200_000 });
    // Another model keeps the conversation and loses the window the host named for the old one.
    expect(contextOf(kept([first, { kind: "switch", what: "model", from: "m", to: "n" }]))).toMatchObject({ used: 10_000, hostWindow: null, model: null });
    // Another agent starts from nothing.
    expect(contextOf(kept([first, { kind: "switch", what: "host", from: "claude", to: "codex" }]))).toEqual(NO_CONTEXT);
  });

  it("warns when what is carried to a smaller window exceeds it", () => {
    const small = windowFor(null, null, "claude-4-sonnet");
    expect(switchCheck({ purpose: SESSION_PURPOSES.assistant, change: { model: "claude-4-sonnet" }, used: 250_000, destinationWindow: small })).toEqual({ kind: "over", carried: 250_000, window: 200_000 });
    expect(switchCheck({ purpose: SESSION_PURPOSES.assistant, change: { model: "claude-4-sonnet" }, used: 150_000, destinationWindow: small })).toEqual({ kind: "fits" });
    // An ordinary conversation is handed on to another agent, so it is weighed there too.
    expect(switchCheck({ purpose: SESSION_PURPOSES.plan, change: { host: "codex" }, used: 250_000, destinationWindow: small }).kind).toBe("over");
    // With either figure unknown there is nothing to weigh, and nothing is invented.
    expect(switchCheck({ purpose: SESSION_PURPOSES.assistant, change: { model: "x" }, used: null, destinationWindow: small }).kind).toBe("fits");
    expect(switchCheck({ purpose: SESSION_PURPOSES.assistant, change: { model: "x" }, used: 250_000, destinationWindow: null }).kind).toBe("fits");
  });

  it("counts none of the earlier conversation when a shift's session starts fresh on another agent", () => {
    const small = windowFor(null, null, "claude-4-sonnet");
    // However large the conversation was, a fresh shift session starts from the shift's files.
    for (const used of [5_000, 900_000, null]) {
      expect(switchCheck({ purpose: SESSION_PURPOSES.shift, change: { host: "codex" }, used, destinationWindow: small })).toEqual({ kind: "fresh" });
      expect(switchCheck({ purpose: SESSION_PURPOSES.shift, change: { connection: "work" }, used, destinationWindow: small })).toEqual({ kind: "fresh" });
    }
    // A model change on the same connection keeps the session, so it is weighed.
    expect(switchCheck({ purpose: SESSION_PURPOSES.shift, change: { model: "claude-4-sonnet" }, used: 900_000, destinationWindow: small }).kind).toBe("over");
  });
});
