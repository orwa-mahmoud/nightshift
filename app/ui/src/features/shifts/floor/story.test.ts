import { describe, expect, it } from "vitest";
import { TOLD_EVENTS, TOLD_RECORDS, toldAt } from "./activity.fixture";
import { storyOf } from "./story";

const PAUSES = [{ from: toldAt("20:42"), to: toldAt("20:50"), why: "owner", said: "Dinner" }] as const;

describe("the story of a shift in words", () => {
  it("tells every step the floor acts out once, in order, whatever order and however often it was told", () => {
    const story = storyOf([...TOLD_EVENTS].reverse(), [...TOLD_RECORDS, ...TOLD_RECORDS], PAUSES);
    const told = story.flatMap((line) => (line.kind === "moment" ? [] : [line.kind === "step" ? line.word : line.kind]));
    expect(told).toEqual([
      "seriousFindings", "changesRequested", "approved", "mergeFailed", "integrated",
      "presented", "presented", "presented", "ballot", "ballot", "ballot", "verdict", "paused", "resumed",
    ]);
    expect(story.filter(({ kind }) => kind === "moment")).toHaveLength(TOLD_EVENTS.length);
    expect(story.map(({ at }) => Date.parse(at))).toEqual(story.map(({ at }) => Date.parse(at)).sort((left, right) => left - right));
  });

  it("tells of a recommendation, not a vote, where the Coordinator decides", () => {
    const records = TOLD_RECORDS.map((record) => (record.kind === "competition" ? { ...record, strategy: "coordinator" as const } : record));
    const told = storyOf([], records, []).flatMap((line) => (line.kind === "step" && line.who?.role === "judge" ? [line.word] : []));
    expect(told).toEqual(["advice", "advice", "advice"]);
  });

  it("names the Judge that voted and the candidate it is about", () => {
    const who = storyOf([], TOLD_RECORDS, []).flatMap((line) => (line.kind === "step" && line.who !== null ? [line.who] : []));
    expect(who.map(({ role, number }) => `${role ?? ""}${String(number)}`)).toEqual(["builder1", "builder2", "builder3", "judge1", "judge2", "judge3"]);
  });
});
