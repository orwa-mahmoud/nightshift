import type { TimelineKind, TimelineSeat } from "@contracts/timeline";
import { describe, expect, it } from "vitest";
import { castOf } from "./cast";
import { playOn } from "./playback";
import { floorAt } from "./replay";
import { SIX_ITEMS, sixAt } from "./six-runs.fixture";
import { stageAt } from "./stage";

const seat = (from: string, to: string | null, itemId: string, host: string, model: string, role: TimelineSeat["role"] = null): TimelineSeat => ({
  from: Date.parse(sixAt(from)) / 1000,
  to: to === null ? null : Date.parse(sixAt(to)) / 1000,
  itemId,
  role,
  lane: null,
  host,
  model,
});

const moment = (kind: TimelineKind, time: string, itemId: string | null, role: TimelineSeat["role"] = null) => ({
  id: `${kind}:${time}:${itemId ?? ""}`,
  kind,
  at: sixAt(time),
  itemId,
  decisionId: null,
  title: null,
  role,
  lane: null,
  failed: false,
});

describe("the workshop at a moment", () => {
  // Opus starts item 1 and gives it to Grok; Grok finishes; GPT takes the shift over for item 2.
  const events = [
    moment("start", "06:00", null),
    moment("item-started", "06:00", "a1aa"),
    moment("helper-joined", "06:10", "a1aa", "helper"),
    moment("helper-ended", "06:30", "a1aa", "helper"),
    moment("item-finished", "06:40", "a1aa"),
    moment("item-started", "07:00", "b2bb"),
    moment("clock-out", "08:00", null),
  ];
  const cast = castOf(events, [seat("06:00", "06:40", "a1aa", "claude", "claude-opus-5-5"), seat("06:10", "06:30", "a1aa", "cursor", "grok-4.7-xhigh", "helper"), seat("07:00", "07:50", "b2bb", "codex", "gpt-6.2-sol")]);
  const items = SIX_ITEMS.slice(0, 2);
  const stage = (time: string) => {
    const at = Date.parse(sixAt(time));
    const { actors, papers } = stageAt(floorAt(items, events, at), cast, at);
    const name = (id: string) => cast.figures.find((figure) => figure.id === id)?.name;
    return {
      atDesks: actors.filter((actor) => actor.slot !== null).map((actor) => [name(actor.figureId), actor.papers, actor.asleep]),
      hanging: papers.filter((paper) => paper.holders.length === 0).map((paper) => paper.itemId),
    };
  };

  it("gives a paper to the helper that works it, back to the coordinator, and then to the board", () => {
    expect(stage("06:05")).toEqual({ atDesks: [["Opus 5.5", ["a1aa"], false]], hanging: ["b2bb"] });
    expect(stage("06:20")).toEqual({ atDesks: [["Opus 5.5", [], true], ["Grok 4.7", ["a1aa"], false]], hanging: ["b2bb"] });
    expect(stage("06:35")).toEqual({ atDesks: [["Opus 5.5", ["a1aa"], false]], hanging: ["b2bb"] });
    expect(stage("06:45").hanging).toEqual(["a1aa", "b2bb"]);
  });

  it("sends one coordinator to the bench when another model takes the shift over, and everyone once it ends", () => {
    expect(stage("07:10").atDesks).toEqual([["GPT 6.2", ["b2bb"], false]]);
    expect(stage("08:00").atDesks).toEqual([]);
  });

  it("makes one model at work twice at once two figures, and the same figure again once it is free", () => {
    const twice = castOf(
      [moment("helper-joined", "06:00", "a1aa", "helper"), moment("helper-joined", "06:05", "b2bb", "helper"), moment("helper-ended", "06:10", "a1aa", "helper"), moment("helper-joined", "06:20", "c3cc", "helper")],
      ["a1aa", "b2bb", "c3cc"].map((item, index) => seat(["06:00", "06:05", "06:20"][index] ?? "06:00", null, item, "cursor", "grok-4.7", "helper")),
      { host: "claude", model: "claude-opus-5-5" },
    );
    const helpers = twice.turns.filter((turn) => turn.slot > 0);
    expect(new Set(helpers.map((turn) => turn.figureId)).size).toBe(2);
    expect(helpers[2]).toMatchObject({ figureId: helpers[0]?.figureId, slot: helpers[0]?.slot });
  });
});

describe("playing a shift", () => {
  it("stops at each moment on the way, and gets through a long wait in seconds", () => {
    const hour = 60 * 60 * 1000;
    const times = [0, 1000, 9 * hour];
    expect(playOn(times, 0, 60_000, "normal")).toBe(1000);
    expect(playOn(times, 1000, 3000, "normal")).toBe(9 * hour);
    expect(playOn(times, 9 * hour, 100, "normal")).toBe(9 * hour);
  });
});
