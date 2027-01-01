import type { SessionSaidResponse } from "@contracts/agent-sessions";
import { describe, expect, it } from "vitest";
import { withEarlier, withNewest } from "./use-said";

const answer = (texts: readonly string[], place: Partial<NonNullable<SessionSaidResponse["part"]>> = {}): SessionSaidResponse => ({
  title: null,
  folder: null,
  project: null,
  standing: { kind: "unknown" },
  part: { events: texts.map((text) => ({ at: "", event: { kind: "message", role: "assistant", text } })), before: null, end: "", afresh: false, ...place },
});
const texts = (said: { readonly events: readonly { readonly seq: number; readonly event: object }[] | null }) => said.events?.map(({ event }) => ("text" in event ? event.text : ""));

describe("what is read of a session", () => {
  it("joins what came later and what was said before, in order and each numbered once", () => {
    const first = withNewest(undefined, answer(["c", "d"], { before: "20", end: "40" }), null);
    const later = withNewest(first, answer(["e"], { end: "50" }), "40");
    const whole = withEarlier(later, answer(["a", "b"], { before: null, end: "20" }));
    expect(texts(whole)).toEqual(["a", "b", "c", "d", "e"]);
    expect(whole.events?.map(({ seq }) => seq)).toEqual([-2, -1, 0, 1, 2]);
    expect([whole.before, whole.end]).toEqual([null, "50"]);
  });

  it("begins anew when the agent wrote its record again", () => {
    const first = withNewest(undefined, answer(["a", "b"], { before: "9", end: "40" }), null);
    expect(texts(withNewest(first, answer(["z"], { end: "5", afresh: true }), "40"))).toEqual(["z"]);
  });
});
