import type { TimelineEvent, TimelineRecord } from "@contracts/timeline";
import { describe, expect, it } from "vitest";
import { activityOf, type AllowanceNames, energyAt } from "./activity";
import { TOLD_EVENTS, TOLD_RECORDS, toldAt } from "./activity.fixture";
import { competitionAt } from "./scene/competition-state";
import { REVIEW_PHASES, reviewAt } from "./scene/review-state";
import { sceneAt } from "./scene/shows";
import { SIX_EVENTS, sixAt } from "./six-shifts.fixture";

const NAMES: AllowanceNames = { allowance: (host, number) => `${host}${String(number ?? "")}`, window: (limit, window) => `${limit}${window}` };
const told = activityOf(TOLD_EVENTS, TOLD_RECORDS);
const phaseAt = (time: string) => reviewAt(told.reviews.get("a1aa") ?? [], toldAt(time)).phase;

describe("what a shift's records give the scenes", () => {
  it("takes from the moments alone that a review came and went, and no finding, approval, vote or allowance", () => {
    const { reviews, competitions, readings } = activityOf(SIX_EVENTS, []);
    expect(reviews.get("b2bb")?.map((step) => step.kind)).toEqual(["finished", "asked", "ended"]);
    expect([competitions.size, readings.length]).toEqual([0, 0]);
  });

  it("does not take a Builder that failed or left for one that finished, nor a Reviewer that broke off for one that ended", () => {
    const ended = (role: "builder" | "reviewer", extra: Partial<TimelineEvent>): TimelineEvent[] => SIX_EVENTS.filter((event) => event.itemId === "b2bb").map((event) => (event.kind === "agent-ended" && event.role === role ? { ...event, ...extra } : event));
    const kinds = (events: readonly TimelineEvent[]) => activityOf(events, []).reviews.get("b2bb")?.map((step) => step.kind);
    expect(kinds(ended("builder", { failed: true }))).not.toContain("finished");
    expect(kinds(ended("builder", { left: "crashed" }))).not.toContain("finished");
    expect(kinds(ended("reviewer", { failed: true }))?.at(-1)).toBe("cancelled");
  });

  it("follows a review through its rounds, with who took the fix up", () => {
    expect(["20:09", "20:10", "20:12", "20:14", "20:15", "20:17", "20:20", "20:22", "20:25", "20:26", "20:30"].map(phaseAt)).toEqual(
      ["working", "made", "reading", "found", "returned", "fixing", "made", "reading", "approved", "mergeFailed", "integrated"]);
  });

  it("keeps an approval when the Reviewer's session closes after it", () => {
    const joined = TOLD_EVENTS.filter((event) => event.role === "reviewer");
    const closes = joined.map((event): TimelineEvent => ({ ...event, id: "closed", kind: "agent-ended", at: new Date(toldAt("20:25") + 30_000).toISOString() }));
    const { reviews } = activityOf([...TOLD_EVENTS, ...closes], TOLD_RECORDS);
    expect(reviewAt(reviews.get("a1aa") ?? [], toldAt("20:25") + 40_000).phase).toBe(REVIEW_PHASES.approved);
  });

  it("gives the same steps whatever order the records arrive in, and counts one told twice once", () => {
    const shuffled = activityOf([...TOLD_EVENTS].reverse(), [...TOLD_RECORDS, ...TOLD_RECORDS]);
    expect(shuffled.reviews.get("a1aa")).toEqual(told.reviews.get("a1aa"));
    expect(shuffled.competitions.get("b2bb")).toEqual(told.competitions.get("b2bb"));
  });

  it("gives a competition its candidates, ballots and verdict as recorded", () => {
    const record = told.competitions.get("b2bb");
    if (record === undefined) throw new Error("no competition");
    const at = (time: string) => competitionAt(record, { at: toldAt(time) + 30_000, gesture: 1000 });
    expect(at("20:39").ballots.map((ballot) => ballot.status === "shown" && "choice" in ballot.vote ? ballot.vote.choice : null)).toEqual([2, 1, 2]);
    expect(at("20:39").resolution.kind).toBe("pending");
    expect(at("20:41").resolution).toMatchObject({ kind: "final", choice: { winner: 2 } });
  });

  it("keeps a competition at its desk while what it chose is merged, and gives way to a review of that", () => {
    const step = (time: string, what: "integrated" | "asked"): TimelineRecord => ({ id: `${what}:b2bb`, at: new Date(toldAt(time)).toISOString(), itemId: "b2bb", role: what === "asked" ? "reviewer" : null, number: null, kind: "review", step: what });
    const merged = activityOf(TOLD_EVENTS, [...TOLD_RECORDS, step("20:43", "integrated")]);
    expect([sceneAt(merged, "b2bb", toldAt("20:44")), sceneAt(merged, "a1aa", toldAt("20:44"))]).toEqual(["competition", "review"]);
    expect(sceneAt(activityOf(TOLD_EVENTS, [...TOLD_RECORDS, step("20:43", "asked")]), "b2bb", toldAt("20:44"))).toBe("review");
  });
});

describe("the allowances at an instant", () => {
  const at = (time: string) => energyAt(told, toldAt(time), NAMES);

  it("gives agents on one account one allowance, and another host its own", () => {
    const { dispensers, draws } = at("20:05");
    expect(dispensers.map(({ provider }) => provider)).toEqual(["claude", "codex"]);
    expect(dispensers[0]?.windows.map(({ remaining }) => remaining)).toEqual([80, 64]);
    const shared = ["builder-a1aa", "builder1-b2bb", "builder2-b2bb"].map((agent) => draws.get(agent)?.dispenserId);
    expect(new Set(shared).size).toBe(1);
    expect(draws.get("builder-c3cc")?.dispenserId).not.toBe(shared[0]);
    expect(draws.has("builder3-b2bb")).toBe(false);
  });

  it("never merges agents whose account is unknown", () => {
    const unknown = (agent: "builder" | "reviewer"): TimelineRecord => ({ id: agent, at: sixAt("06:05"), itemId: "a1", role: agent, number: null, kind: "allowance", reading: { host: "cursor", connection: null, account: null, limit: "", window: null, remainingPercent: null, resetsAt: null, availability: "unknown" } });
    const { dispensers } = energyAt(activityOf([], [unknown("builder"), unknown("reviewer")]), Date.parse(sixAt("06:10")), NAMES);
    expect(dispensers).toHaveLength(2);
    expect(new Set(dispensers.map(({ mark }) => mark)).size).toBe(2);
    expect(dispensers[0]?.windows).toMatchObject([{ remaining: null, availability: "unknown" }]);
  });

  it("takes a reading that names no account for the account its agent is known to draw on, and stops nobody over it", () => {
    const nameless = TOLD_RECORDS.filter((record) => record.kind === "allowance").slice(0, 1).map((record): TimelineRecord => ({ ...record, id: "printed", at: new Date(toldAt("20:06")).toISOString(), reading: { ...record.reading, account: null, remainingPercent: 70 } }));
    const { dispensers, draws } = energyAt(activityOf(TOLD_EVENTS, [...TOLD_RECORDS, ...nameless]), toldAt("20:07"), NAMES);
    expect(dispensers.map(({ provider }) => provider)).toEqual(["claude", "codex"]);
    expect(dispensers[0]?.windows[0]?.remaining).toBe(70);
    expect(draws.get("builder-a1aa")?.dispenserId).toBe(dispensers[0]?.id);
  });

  it("has an agent wait from its limit until it is revived, not until the reset or the refresh", () => {
    const waits = (time: string) => at(time).draws.get("builder-c3cc")?.waitsSince ?? null;
    expect([waits("20:39"), waits("20:45"), waits("20:52"), waits("20:54"), waits("20:56")]).toEqual([null, toldAt("20:40"), toldAt("20:40"), toldAt("20:40"), null]);
    expect(at("20:45").draws.get("builder-a1aa")?.waitsSince).toBeNull();
    const codex = (time: string) => at(time).dispensers[1]?.windows[0];
    expect(codex("20:45")).toMatchObject({ remaining: 0, previous: 35, availability: "limited", stale: false });
    expect(codex("20:52")).toMatchObject({ availability: "unknown", stale: true });
    expect(codex("20:55")).toMatchObject({ remaining: 100, previous: 0, availability: "available", availableSince: toldAt("20:54"), stale: false });
  });

  it("lets an agent that fell back to another allowance go on", () => {
    const fell = TOLD_RECORDS.filter((record) => record.kind === "allowance").slice(0, 1).map((record): TimelineRecord => ({ ...record, id: "fell", at: new Date(toldAt("20:42")).toISOString(), itemId: "c3cc" }));
    const { draws, dispensers } = energyAt(activityOf(TOLD_EVENTS, [...TOLD_RECORDS, ...fell]), toldAt("20:43"), NAMES);
    expect(draws.get("builder-c3cc")).toEqual({ dispenserId: dispensers[0]?.id, waitsSince: null });
  });

  it("says until when it holds, so nothing between two changes differs", () => {
    const { until } = at("20:41");
    expect(until).toBe(toldAt("20:50"));
    const earlier = energyAt(told, until - 1, NAMES);
    expect({ ...earlier, from: 0 }).toEqual({ ...at("20:41"), from: 0 });
  });
});
