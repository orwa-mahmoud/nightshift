import type { TimelineEvent, TimelineKind } from "@contracts/timeline";
import { describe, expect, it } from "vitest";
import { castOf, type CastSeat } from "./cast";
import { floorAt, withLive } from "./replay";
import { cupPlace, routeBetween } from "./scene/energy-route";
import { DeskPlaces, planOf } from "./scene/plan";
import { LEAD_DESK, seatingAt, seatingOf } from "./seating";
import { SIX_EVENTS, SIX_ITEMS, sixAt } from "./six-shifts.fixture";
import { stageAt } from "./stage";

const moment = (time: string, kind: TimelineKind, itemId: string | null = null, extra: Partial<TimelineEvent> = {}): TimelineEvent => ({
  id: `${kind}:${itemId ?? ""}:${extra.role ?? ""}${String(extra.number ?? "")}:${time}`,
  kind, at: sixAt(time), itemId, decisionId: null, title: null, role: null, number: null, failed: false, left: null, said: null,
  ...extra,
});
const helper = { role: "builder" } as const;
const review = { role: "reviewer" } as const;
const attempt = (number: number) => ({ role: "builder", number }) as const;
const judge = (number: number) => ({ role: "judge", number }) as const;
const on = (time: string): number => Date.parse(sixAt(time));
const ITEM = "a1aa";

/** Who sits at each desk at a moment, by the chair. */
const desksAt = (events: readonly TimelineEvent[], time: string) => {
  const { desks, seats } = seatingAt(seatingOf(events), on(time));
  return Object.fromEntries(desks.map((desk) => [desk.id, Object.fromEntries([...seats].filter(([, seat]) => seat.deskId === desk.id).map(([id, seat]) => [id, `${seat.side} ${String(seat.index)}`]))]));
};

/** Three candidates and two Judges on one item, and a Builder on another. */
const COMPETITION = [
  moment("06:00", "start"),
  moment("06:05", "agent-joined", ITEM, attempt(1)), moment("06:05", "agent-joined", ITEM, attempt(2)), moment("06:06", "agent-joined", ITEM, attempt(3)),
  moment("06:07", "agent-joined", "b2bb", helper),
  moment("06:20", "agent-joined", ITEM, judge(1)), moment("06:20", "agent-joined", ITEM, judge(2)),
  moment("06:40", "agent-ended", ITEM, judge(1)), moment("06:40", "agent-ended", ITEM, judge(2)),
  moment("06:41", "agent-ended", ITEM, attempt(1)), moment("06:41", "agent-ended", ITEM, attempt(2)), moment("06:41", "agent-ended", ITEM, attempt(3)),
  moment("06:50", "item-finished", ITEM),
];

describe("one desk for everyone on an item", () => {
  it("seats five agents in five chairs of one desk, the Judges across from the Builders, and another item's Builder at its own", () => {
    expect(desksAt(COMPETITION, "06:30")).toEqual({
      [LEAD_DESK]: { coordinator: "near 0" },
      [ITEM]: { [`builder1-${ITEM}`]: "near 0", [`builder2-${ITEM}`]: "near 1", [`builder3-${ITEM}`]: "near 2", [`judge1-${ITEM}`]: "far 0", [`judge2-${ITEM}`]: "far 1" },
      b2bb: { "builder-b2bb": "near 0" },
    });
  });

  it("grows as they come, gives the coordinator a chair there once the work is its own, and goes when the item closes", () => {
    const size = (time: string) => seatingAt(seatingOf(COMPETITION), on(time)).desks.find((desk) => desk.itemId === ITEM);
    expect(size("06:05")).toMatchObject({ near: 2, far: 0 });
    expect(size("06:30")).toMatchObject({ near: 3, far: 2 });
    expect(desksAt(COMPETITION, "06:45")[ITEM]).toEqual({ coordinator: "near 3" });
    expect(size("06:50")).toBeUndefined();
  });

  it("seats those who came at once the same way whatever order their moments arrive in", () => {
    const told = [COMPETITION[0], COMPETITION[2], COMPETITION[1], ...COMPETITION.slice(3)].filter((event) => event !== undefined);
    expect(desksAt(told, "06:05")).toEqual(desksAt(COMPETITION, "06:05"));
  });

  it("sits the coordinator at the item it works itself, the Reviewer across from it, and at its own desk in between", () => {
    const events = [moment("06:00", "start"), moment("06:01", "item-started", ITEM), moment("06:20", "agent-joined", ITEM, review), moment("06:30", "agent-ended", ITEM, review), moment("06:40", "item-finished", ITEM)];
    expect(desksAt(events, "06:00")).toEqual({ [LEAD_DESK]: { coordinator: "near 0" } });
    expect(desksAt(events, "06:25")[ITEM]).toEqual({ coordinator: "near 0", [`reviewer-${ITEM}`]: "far 0" });
    expect(desksAt(events, "06:40")).toEqual({ [LEAD_DESK]: { coordinator: "near 0" } });
  });
});

describe("chairs through a handoff", () => {
  // The Builder crashes and another takes over; a Reviewer reads the work, goes, and comes back.
  const events = [
    moment("06:00", "start"),
    moment("06:05", "agent-joined", ITEM, helper),
    moment("06:10", "agent-joined", "b2bb", helper),
    moment("06:20", "agent-ended", ITEM, { ...helper, left: "crashed" }),
    moment("06:30", "agent-joined", ITEM, helper),
    moment("06:40", "agent-joined", ITEM, review),
    moment("06:50", "agent-ended", ITEM, review),
    moment("06:55", "agent-joined", ITEM, review),
  ];

  it("gives a replacement the chair of whoever left, a returning Reviewer its own, and moves no desk", () => {
    const before = seatingAt(seatingOf(events), on("06:10"));
    const empty = seatingAt(seatingOf(events), on("06:25"));
    const after = seatingAt(seatingOf(events), on("06:55"));
    const builder = `builder-${ITEM}`;
    expect(after.seats.get(builder)).toMatchObject({ side: before.seats.get(builder)?.side, index: before.seats.get(builder)?.index });
    expect(empty.seats.has(builder)).toBe(false);
    expect(empty.desks.find((desk) => desk.itemId === ITEM)?.place).toBe(before.desks.find((desk) => desk.itemId === ITEM)?.place);
    expect(after.desks.map((desk) => [desk.id, desk.place])).toEqual(before.desks.map((desk) => [desk.id, desk.place]));
    expect(after.seats.get(`reviewer-${ITEM}`)).toMatchObject({ side: "far", index: 0, since: on("06:55") });
  });

  it("gives a desk whose people have finished to the next item, and keeps the one an agent left unfinished", () => {
    const others = [
      moment("06:00", "start"),
      moment("06:01", "item-started", "0lead"),
      moment("06:05", "agent-joined", ITEM, helper), moment("06:06", "agent-joined", "b2bb", helper),
      moment("06:20", "agent-ended", ITEM, { ...helper, failed: true, left: "crashed" }), moment("06:21", "agent-ended", "b2bb", helper),
      moment("06:30", "agent-joined", "c3cc", helper),
    ];
    const placesAt = (time: string) => Object.fromEntries(seatingAt(seatingOf(others), on(time)).desks.map(({ id, place }) => [id, place]));
    const before = placesAt("06:21");
    expect(placesAt("06:30")).toEqual({ "0lead": before["0lead"], [ITEM]: before[ITEM], c3cc: before.b2bb });
  });

  it("has nobody at the desk once the item closed, even where the records never say that the Builder ended", () => {
    const closed = [moment("06:00", "start"), moment("06:05", "agent-joined", ITEM, helper), moment("06:40", "item-finished", ITEM)];
    const late = [...closed, moment("06:45", "agent-ended", ITEM, { ...helper, failed: true, left: "crashed" })];
    expect(Object.keys(desksAt(closed, "06:40"))).toEqual([LEAD_DESK]);
    expect(floorAt(SIX_ITEMS, late, on("06:45")).exits).toEqual([]);
  });
});

describe("the same seating however the moment is reached", () => {
  const all = [...SIX_EVENTS, ...COMPETITION.filter((event) => event.kind !== "start").map((event) => ({ ...event, itemId: `x${event.itemId ?? ""}`, id: `x${event.id}` }))];
  const times = [...new Set(all.map((event) => Date.parse(event.at)))].sort((left, right) => left - right);
  const drawn = (events: readonly TimelineEvent[], at: number) => {
    const cast = castOf(events, [], { host: "claude", connection: null, model: "claude-opus-5-5" });
    const { actors, desks } = stageAt(floorAt(SIX_ITEMS, events, at), cast, at);
    return { desks, seated: actors.filter((actor) => actor.seat !== null).map(({ figureId, workerId, seat }) => ({ figureId, workerId, seat })) };
  };

  it("is at every moment what the archive shows there, live and after a reconnect that tells some moments twice", () => {
    for (const at of times) {
      const told = all.filter((event) => Date.parse(event.at) <= at);
      const cut = Math.floor(told.length / 2);
      const reconnected = withLive(told.slice(0, cut), [...told.slice(cut), ...told]);
      expect(drawn(told, at)).toEqual(drawn(all, at));
      expect(drawn(reconnected, at)).toEqual(drawn(all, at));
    }
  });

  it("holds nothing more for a moment that moves nobody, so a long shift takes no more room than its moves", () => {
    const parked = Array.from({ length: 300 }, (_, index) => moment("06:30", "decision-parked", "b2bb", { id: `parked-${String(index)}`, at: new Date(on("06:30") + index * 1000).toISOString(), decisionId: "d1" }));
    const quiet = seatingOf(COMPETITION);
    const busy = seatingOf([...COMPETITION, ...parked]);
    expect(busy.moments).toHaveLength(quiet.moments.length);
    expect(seatingAt(busy, on("06:34"))).toEqual(seatingAt(quiet, on("06:34")));
  });

  it("is the same again after going on and back", () => {
    const history = seatingOf(all);
    const forward = times.map((at) => seatingAt(history, at));
    const backward = times.toReversed().map((at) => seatingAt(history, at)).reverse();
    expect(backward).toEqual(forward);
  });

  it("never has an agent in two chairs or two agents in one", () => {
    for (const at of times) {
      const { seated } = drawn(all, at);
      for (const list of [seated.map((each) => each.figureId), seated.map((each) => each.workerId), seated.map(({ seat }) => `${seat?.deskId ?? ""} ${seat?.side ?? ""} ${String(seat?.index)}`)]) expect(new Set(list).size).toBe(list.length);
    }
  });
});

describe("what the records of a seat say about it", () => {
  const stretch = (from: string, role: CastSeat["role"], number: number | null): CastSeat => ({ from: on(from) / 1000, to: null, itemId: ITEM, role, number, host: "claude", connection: null, model: "claude-opus-5-5", subagent: false });

  it("names the role, the candidate and the character of each agent, and no character where the archive has none", () => {
    const seats = [{ ...stretch("06:05", "builder", 1), character: { name: "Inspector", mark: "I" } }, stretch("06:05", "builder", 2)];
    const at = on("06:10");
    const stage = stageAt(floorAt(SIX_ITEMS, COMPETITION, at), castOf(COMPETITION, seats), at);
    const places = new DeskPlaces(seatingOf(COMPETITION).places, 0, -2);
    const desk = planOf(stage, places, { minX: -9, maxX: 9, minZ: -4, maxZ: 4 }, []).desks.find((each) => each.itemId === ITEM);
    expect(desk?.seats.map(({ agentId, role, number, character }) => [agentId, role, number, character?.name ?? null])).toEqual([
      [`builder1-${ITEM}`, "builder", 1, "Inspector"], [`builder2-${ITEM}`, "builder", 2, null], [`builder3-${ITEM}`, "builder", 3, null],
    ]);
  });
});

describe("a tube to every seat", () => {
  it("has a way over the floor to a cup beside each chair of a crowded desk, clear of everything that stands there", () => {
    const at = on("06:30");
    const cast = castOf(COMPETITION, []);
    const bounds = { minX: -12, maxX: 12, minZ: -4, maxZ: 4 };
    const { desks, obstacles } = planOf(stageAt(floorAt(SIX_ITEMS, COMPETITION, at), cast, at), new DeskPlaces(cast.seating.places, 0, -2), bounds, []);
    const seats = desks.flatMap((desk) => desk.seats.map((seat) => seat.at));
    expect(seats).toHaveLength(7);
    seats.forEach((seat, number) => {
      const cup = cupPlace(seat, obstacles, seats.filter((other) => other !== seat));
      const way = routeBetween({ x: -11, z: -3 }, cup, obstacles, bounds, number);
      way.slice(1).forEach((corner, index) => {
        const from = way[index] ?? corner;
        for (const box of obstacles) expect(Math.max(from.x, corner.x) > box.minX && Math.min(from.x, corner.x) < box.maxX && Math.max(from.z, corner.z) > box.minZ && Math.min(from.z, corner.z) < box.maxZ).toBe(false);
      });
    });
  });
});

describe("the room the desks stand in", () => {
  const [plain, contested] = [{ contested: false }, { contested: true }];
  const sizes = [{ near: 1, far: 0, ...plain }, { near: 3, far: 2, ...contested }, { near: 1, far: 1, ...plain }, { near: 2, far: 0, ...plain }, { near: 1, far: 0, ...plain }, { near: 4, far: 3, ...contested }];
  const places = new DeskPlaces(sizes, 0, -1.8);
  const chairs = sizes.flatMap((size, place) => (["near", "far"] as const).flatMap((side) => Array.from({ length: size[side] }, (_, index) => ({ place, chair: { side, index } }))));

  it("stands every table with a board nearer to the wall than the other desks, so no board hides one behind it", () => {
    const rows = (board: boolean) => sizes.flatMap((size, place) => (size.contested === board ? [places.at(place).z] : []));
    expect(Math.max(...rows(true))).toBeLessThanOrEqual(Math.min(...rows(false)));
  });

  it("leaves room for a figure between any two chairs", () => {
    const spots = chairs.map(({ place, chair }) => places.chair(place, chair));
    const gaps = spots.flatMap((spot, index) => spots.slice(index + 1).map((other) => Math.hypot(spot.x - other.x, spot.z - other.z)));
    expect(Math.min(...gaps)).toBeGreaterThan(1);
  });

  it("leads from any chair to any other past every other chair", () => {
    for (const from of chairs) {
      for (const to of chairs) {
        const [start, end] = [places.chair(from.place, from.chair), places.chair(to.place, to.chair)];
        let here: { readonly x: number; readonly z: number } = start;
        for (const next of places.way(start, end)) {
          for (const { x, z } of chairs.map(({ place, chair }) => places.chair(place, chair)).filter((spot) => ![start, end].some((own) => Math.hypot(own.x - spot.x, own.z - spot.z) < 0.01))) {
            const along = Math.max(0, Math.min(1, ((x - here.x) * (next.x - here.x) + (z - here.z) * (next.z - here.z)) / (Math.hypot(next.x - here.x, next.z - here.z) ** 2 || 1)));
            expect(Math.hypot(here.x + along * (next.x - here.x) - x, here.z + along * (next.z - here.z) - z)).toBeGreaterThan(0.5);
          }
          here = next;
        }
        expect([here.x, here.z]).toEqual([end.x, end.z]);
      }
    }
  });
});
