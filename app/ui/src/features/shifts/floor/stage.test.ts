import type { LeaveReason, TimelineKind } from "@contracts/timeline";
import { describe, expect, it } from "vitest";
import { castOf, type CastSeat } from "./cast";
import { playOn } from "./playback";
import { floorAt } from "./replay";
import { SIX_ITEMS, sixAt } from "./six-shifts.fixture";
import { seatingAt } from "./seating";
import { stageAt } from "./stage";

const seat = (from: string, to: string | null, itemId: string, host: string, model: string, role: CastSeat["role"] = null): CastSeat => ({
  from: Date.parse(sixAt(from)) / 1000,
  to: to === null ? null : Date.parse(sixAt(to)) / 1000,
  itemId,
  role,
  number: null,
  host,
  connection: null,
  model,
  subagent: false,
});

const moment = (kind: TimelineKind, time: string, itemId: string | null, role: CastSeat["role"] = null) => ({
  id: `${kind}:${time}:${itemId ?? ""}`,
  kind,
  at: sixAt(time),
  itemId,
  decisionId: null,
  title: null,
  role,
  number: null,
  failed: false,
  left: null,
  said: null,
});

describe("the workshop at a moment", () => {
  // Opus starts item 1 and gives it to Grok; Grok finishes; GPT takes the shift over for item 2.
  const events = [
    moment("start", "06:00", null),
    moment("item-started", "06:00", "a1aa"),
    moment("agent-joined", "06:10", "a1aa", "builder"),
    moment("agent-ended", "06:30", "a1aa", "builder"),
    moment("item-finished", "06:40", "a1aa"),
    moment("item-started", "07:00", "b2bb"),
    moment("clock-out", "08:00", null),
  ];
  const cast = castOf(events, [seat("06:00", "06:40", "a1aa", "claude", "claude-opus-5-5"), seat("06:10", "06:30", "a1aa", "cursor", "grok-4.7-xhigh", "builder"), seat("07:00", "07:50", "b2bb", "codex", "gpt-6.2-sol")]);
  const items = SIX_ITEMS.slice(0, 2);
  const stage = (time: string) => {
    const at = Date.parse(sixAt(time));
    const { actors, papers } = stageAt(floorAt(items, events, at), cast, at);
    const name = (id: string) => cast.figures.find((figure) => figure.id === id)?.name;
    return {
      atDesks: actors.filter((actor) => actor.seat !== null).map((actor) => [name(actor.figureId), actor.papers, actor.asleep]),
      hanging: papers.filter((paper) => paper.holders.length === 0).map((paper) => paper.itemId),
      waiting: actors.filter((actor) => actor.waits).map((actor) => name(actor.figureId)),
    };
  };

  it("gives a paper to the helper that works it, back to the coordinator, and then to the board, the coordinator waiting on the helper meanwhile", () => {
    expect(stage("06:05")).toEqual({ atDesks: [["Opus 5.5", ["a1aa"], false]], hanging: ["b2bb"], waiting: [] });
    expect(stage("06:20")).toEqual({ atDesks: [["Opus 5.5", [], false], ["Grok 4.7", ["a1aa"], false]], hanging: ["b2bb"], waiting: ["Opus 5.5"] });
    expect(stage("06:35")).toEqual({ atDesks: [["Opus 5.5", ["a1aa"], false]], hanging: ["b2bb"], waiting: [] });
    expect(stage("06:45").hanging).toEqual(["a1aa", "b2bb"]);
  });

  it("keeps the main agent awake while nobody has an item yet, since it is getting the work ready", () => {
    expect(stage("06:45").atDesks).toEqual([["Opus 5.5", [], false]]);
  });

  it("sends one coordinator to the bench when another model takes the shift over, and everyone once it ends", () => {
    expect(stage("07:10").atDesks).toEqual([["GPT 6.2", ["b2bb"], false]]);
    expect(stage("08:00").atDesks).toEqual([]);
  });

  it("rests an agent whose end was never recorded once the shift has clocked out", () => {
    const cut = [...events.slice(0, 3), moment("clock-out", "06:20", null)];
    const asleep = (time: string) => {
      const at = Date.parse(sixAt(time));
      return stageAt(floorAt(items, cut, at), cast, at).actors.filter((actor) => actor.workerId?.startsWith("builder") === true).map((actor) => actor.asleep);
    };
    expect(asleep("06:15")).toEqual([false]);
    expect(asleep("06:25")).toEqual([true]);
  });

  it("gives a stretch of the main agent that names no model no model of another stretch", () => {
    const unnamed = castOf(events, [seat("06:00", "06:20", "a1aa", "cursor", ""), seat("06:40", null, "b2bb", "cursor", "grok-4.7-low")], { host: "cursor", connection: null, model: "grok-4.7-low" });
    expect(unnamed.figures.filter((figure) => figure.host === "cursor").map((figure) => figure.name)).toEqual([null, "Grok 4.7"]);
  });

  it("makes one model at work twice at once two figures, and the same figure again once it is free", () => {
    const twice = castOf(
      [moment("agent-joined", "06:00", "a1aa", "builder"), moment("agent-joined", "06:05", "b2bb", "builder"), moment("agent-ended", "06:10", "a1aa", "builder"), moment("agent-joined", "06:20", "c3cc", "builder")],
      ["a1aa", "b2bb", "c3cc"].map((item, index) => seat(["06:00", "06:05", "06:20"][index] ?? "06:00", null, item, "cursor", "grok-4.7", "builder")),
      { host: "claude", connection: null, model: "claude-opus-5-5" },
    );
    const helpers = twice.turns.filter((turn) => turn.workerId !== "coordinator");
    expect(new Set(helpers.map((turn) => turn.figureId)).size).toBe(2);
    expect(helpers[2]?.figureId).toBe(helpers[0]?.figureId);
  });
});

describe("an item that changes hands", () => {
  // Claude is signed out, Grok is taken off by the person, and GPT finishes what they left.
  const left = (time: string, reason: LeaveReason) => ({ ...moment("agent-ended", time, "b2bb", "builder"), left: reason });
  const events = [
    moment("start", "06:00", null), moment("item-started", "06:00", "a1aa"),
    moment("agent-joined", "06:10", "b2bb", "builder"), left("06:11", "signed-out"),
    moment("agent-joined", "06:12", "b2bb", "builder"), left("06:20", "taken-off"),
    moment("agent-joined", "06:25", "b2bb", "builder"), moment("agent-ended", "06:40", "b2bb", "builder"), moment("item-finished", "06:41", "b2bb"),
  ];
  const cast = castOf(events, [seat("06:00", null, "a1aa", "cursor", "grok-4.7"), seat("06:10", "06:11", "b2bb", "claude", "claude-opus-5-5", "builder"), seat("06:12", "06:20", "b2bb", "cursor", "grok-4.7", "builder"), seat("06:25", "06:40", "b2bb", "codex", "gpt-6.2-sol", "builder")]);
  const at = (time: string) => stageAt(floorAt(SIX_ITEMS, events, Date.parse(sixAt(time))), cast, Date.parse(sixAt(time)));
  const name = (id: string | null) => cast.figures.find((figure) => figure.id === id)?.name ?? null;

  it("bandages only who crashed, from the crash on, whatever it does next", () => {
    const crashed = [...events.slice(0, 3), left("06:11", "crashed"), ...events.slice(4)];
    const bandaged = (time: string) => stageAt(floorAt(SIX_ITEMS, crashed, Date.parse(sixAt(time))), cast, Date.parse(sixAt(time))).actors.filter((actor) => actor.bandaged).map((actor) => name(actor.figureId));
    expect(bandaged("06:10")).toEqual([]);
    expect(bandaged("06:30")).toEqual(["Opus 5.5"]);
  });
  const told = (time: string) => at(time).departures.map((each) => [name(each.figureId), each.reason, name(each.takenBy)]);

  it("tells everyone who held it and why they left, at any moment", () => {
    expect(told("06:10")).toEqual([]);
    expect(told("06:11")).toEqual([["Opus 5.5", "signed-out", null]]);
    expect(told("06:45")).toEqual([["Opus 5.5", "signed-out", "Grok 4.7"], ["Grok 4.7", "taken-off", "GPT 6.2"]]);
  });

  it("leaves the paper on the empty desk, neither done nor failed, and seats the next one there", () => {
    const paper = at("06:21").papers.find((each) => each.itemId === "b2bb");
    expect(paper).toMatchObject({ state: "working", failed: false, holders: [], left: { chair: { side: "near", index: 0 } } });
    expect(at("06:30").actors.filter((actor) => actor.seat?.deskId === "b2bb" && actor.seat.index === 0).map((actor) => name(actor.figureId))).toEqual(["GPT 6.2"]);
    expect(at("06:30").papers.find((each) => each.itemId === "b2bb")?.left).toBeNull();
  });

  it("keeps the empty desk its place while its paper lies there, and seats a helper of another item elsewhere", () => {
    const other = [...events, moment("agent-joined", "06:11", "c3cc", "builder")];
    const busy = castOf(other, [seat("06:11", null, "c3cc", "cursor", "grok-4.7", "builder")]);
    const places = (time: string) => Object.fromEntries(seatingAt(busy.seating, Date.parse(sixAt(time))).desks.map((desk) => [desk.id, desk.place]));
    expect(places("06:11").c3cc).not.toBe(places("06:11").b2bb);
    expect(places("06:30")).toMatchObject(places("06:11"));
  });

  it("numbers the figures of one model at work at once, the main agent's among them", () => {
    expect(cast.figures.filter((figure) => figure.name === "Grok 4.7").map((figure) => figure.twin)).toEqual([1, 2]);
    expect(cast.figures.find((figure) => figure.name === "Opus 5.5")?.twin).toBeNull();
  });
});

describe("who reads and who brings a decision to the board", () => {
  const decided = (kind: TimelineKind, time: string, itemId: string | null, decisionId: string, role: CastSeat["role"] = null) => ({ ...moment(kind, time, itemId, role), id: `${kind}:${decisionId}`, decisionId });
  // Grok helps on item 1 and parks a question there; the shift parks one of its own; GPT reviews item 1 and parks another; the owner answers the first; the shift waits out a usage limit.
  const events = [
    moment("start", "06:00", null),
    moment("item-started", "06:00", "a1aa"),
    moment("agent-joined", "06:10", "a1aa", "builder"),
    decided("decision-parked", "06:15", "a1aa", "d1", "builder"),
    decided("decision-parked", "06:16", null, "d2"),
    moment("agent-ended", "06:20", "a1aa", "builder"),
    moment("agent-joined", "06:25", "a1aa", "reviewer"),
    decided("decision-parked", "06:27", "a1aa", "d3"),
    decided("decision-answered", "06:30", null, "d1"),
    moment("usage-limit", "06:40", null),
  ];
  const cast = castOf(events, [seat("06:00", null, "a1aa", "claude", "claude-opus-5-5"), seat("06:10", "06:20", "a1aa", "cursor", "grok-4.7-xhigh", "builder"), seat("06:25", null, "a1aa", "codex", "gpt-6.2-sol", "reviewer")]);
  const name = (id: string | undefined) => cast.figures.find((figure) => figure.id === id)?.name;
  const stage = (time: string) => {
    const at = Date.parse(sixAt(time));
    return stageAt(floorAt(SIX_ITEMS.slice(0, 1), events, at), cast, at);
  };
  const noters = (time: string) => Object.fromEntries([...stage(time).notedBy].map(([decisionId, figureId]) => [decisionId, name(figureId)]));

  it("puts every waiting decision on the board in the order it was parked, at an item or not, and takes an answered one down", () => {
    expect(stage("06:17").decisionIds).toEqual(["d1", "d2"]);
    expect(stage("06:28").decisionIds).toEqual(["d1", "d2", "d3"]);
    expect(stage("06:31").decisionIds).toEqual(["d2", "d3"]);
  });

  it("has the helper its moment names bring a decision, else whoever has the item, else the coordinator as messenger", () => {
    expect(noters("06:17")).toEqual({ d1: "Grok 4.7", d2: "Opus 5.5" });
    expect(noters("06:28")).toMatchObject({ d2: "Opus 5.5", d3: "GPT 6.2" });
  });

  it("sends no messenger while the coordinator sleeps out a usage limit", () => {
    expect(noters("06:45")).toEqual({ d3: "GPT 6.2" });
  });

  it("has a reviewer read its paper, and nobody else at a desk", () => {
    const readers = stage("06:28").actors.filter((actor) => actor.seat !== null).map((actor) => [name(actor.figureId), actor.reads]);
    expect(readers).toEqual([["Opus 5.5", false], ["GPT 6.2", true]]);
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
