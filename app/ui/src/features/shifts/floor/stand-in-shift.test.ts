import type { ShiftHistory, ShiftItem } from "@contracts/shifts";
import type { TimelineEvent, TimelineRecord, TimelineResponse } from "@contracts/timeline";
import { describe, expect, it } from "vitest";
import { activityOf, type AllowanceNames, energyAt } from "./activity";
import { castOf } from "./cast";
import { tagOf } from "./characters";
import { breaksOf, floorAt, type ShiftBreak, withLive } from "./replay";
import { competitionAt } from "./scene/competition-state";
import { reviewAt } from "./scene/review-state";
import { seatingAt, seatingOf } from "./seating";
import { stageAt } from "./stage";
import answered from "./stand-in-shift.fixture.json";
import whole from "./whole-shift.fixture.json";

/**
 * A timeline as the core answered it for a shift that ran: two stand-in Codex Builders of one account
 * made the candidates of item 1, three stand-in Judges voted 2 to 1, and a Claude Builder met its weekly
 * limit on item 2 and was gone.
 */
const SHIFT = answered as unknown as TimelineResponse;
/**
 * Another, with its pauses. Item 1 went through three reviews and a Builder on another host, item 2 was
 * ranked by five Judges after a candidate and a Judge that could not start, item 3 was taken over at a
 * usage limit, a subagent built item 5, and its owner stopped the shift for a while.
 */
const WHOLE = whole.timeline as unknown as TimelineResponse;
const PAUSES = breaksOf(whole.history as unknown as ShiftHistory);

const itemsOf = (ids: readonly string[]): readonly ShiftItem[] => ids.map((id, index): ShiftItem => ({ number: index + 1, id, title: id, state: "open", closing: null, ownerMarked: false, receiptId: null, criteria: [], builder: null }));
const ITEMS = itemsOf(["aa11", "bb22"]);
const NAMES: AllowanceNames = { allowance: (host, number) => `${host}${String(number ?? "")}`, window: (limit, window) => `${limit}${window}` };
const timeOf = ({ at }: { readonly at: string }): number => Date.parse(at);
const timesOf = ({ events, records }: TimelineResponse): readonly number[] => [...new Set([...events, ...records].map(timeOf))].sort((left, right) => left - right);
const LAST = timesOf(SHIFT).at(-1) ?? 0;

interface Ran {
  readonly shift: TimelineResponse;
  readonly items: readonly ShiftItem[];
  readonly pauses: readonly ShiftBreak[];
}
/** All the Floor shows of a moment, whatever part of it is drawn. */
const shownIn = ({ shift, items, pauses }: Ran, events: readonly TimelineEvent[], records: readonly TimelineRecord[], at: number) => {
  const activity = activityOf(events, records, shift.seats);
  const { dispensers, draws } = energyAt(activity, at, NAMES);
  const begun = items.flatMap(({ id }) => {
    const record = activity.competitions.get(id);
    return record?.candidates.some(({ since }) => since <= at) === true ? [competitionAt(record, { at, gesture: 1 })] : [];
  });
  return {
    floor: floorAt(items, events, at, {}, { pauses: pauses.filter(({ from }) => from <= at), reviews: activity.reviews }),
    seating: seatingAt(seatingOf(events), at),
    competition: begun[0] ?? null,
    reviews: items.map(({ id }) => reviewAt(activity.reviews.get(id) ?? [], at)),
    dispensers,
    draws,
  };
};
const FIRST: Ran = { shift: SHIFT, items: ITEMS, pauses: [] };
const SECOND: Ran = { shift: WHOLE, items: itemsOf(["aa11", "bb22", "cc33", "dd44", "ee55"]), pauses: PAUSES };
const shownAt = (events: readonly TimelineEvent[], records: readonly TimelineRecord[], at: number) => shownIn(FIRST, events, records, at);

describe("a shift that ran", () => {
  it.each([["a short one", FIRST], ["one with everything in it", SECOND]])("shows the same at every moment while it goes on, after a reconnect, sought back to and from its archive: %s", (_, ran) => {
    const { shift } = ran;
    const times = timesOf(shift);
    expect(times.length).toBeGreaterThan(5);
    for (const at of times) {
      const until = <T extends { readonly at: string }>(all: readonly T[]): readonly T[] => all.filter((one) => timeOf(one) <= at);
      const [events, records] = [until(shift.events), until(shift.records)];
      const archived = shownIn(ran, shift.events, shift.records, at);
      expect(shownIn(ran, events, records, at)).toEqual(archived);
      // What was missed comes late, and what was heard already comes again.
      const back = withLive(events.slice(0, events.length / 2), events);
      expect(shownIn(ran, back, [...records, ...records], at)).toEqual(archived);
    }
  });

  it("shows each recorded ballot and the verdict they came to", () => {
    const { competition } = shownAt(SHIFT.events, SHIFT.records, LAST);
    expect(competition?.ballots.map((ballot) => (ballot.status === "shown" && "choice" in ballot.vote ? ballot.vote.choice : null))).toEqual([2, 1, 2]);
    expect(competition?.resolution).toMatchObject({ kind: "final", choice: { by: "vote", winner: 2 } });
  });

  it("has two Builders of one account draw on one allowance, and a third on its own, at its limit", () => {
    const { draws, dispensers } = shownAt(SHIFT.events, SHIFT.records, LAST);
    expect(draws.get("builder1-aa11")?.dispenserId).toBe(draws.get("builder2-aa11")?.dispenserId);
    expect(dispensers.map(({ provider, windows }) => [provider, windows[0]?.remaining, windows[0]?.availability])).toEqual([["codex", 68, "available"], ["claude", null, "limited"]]);
    expect(draws.get("builder-bb22")?.waitsSince).not.toBeNull();
    expect(draws.has("coordinator")).toBe(false);
  });

  it("names the character of the Builder whose assignment chose one, with its mark where it has one", () => {
    const seats = SHIFT.seats.map((seat) => ({ ...seat, character: seat.character === null ? null : tagOf(seat.character, [{ id: "k3x9", avatar: "★", example: "inspector" }]) }));
    const joined = SHIFT.events.filter(({ role }) => role === "builder").map(timeOf);
    const at = Math.max(...joined.slice(0, 2));
    const actors = stageAt(floorAt(ITEMS, SHIFT.events, at), castOf(SHIFT.events, seats), at).actors;
    const of = (workerId: string) => actors.find((actor) => actor.workerId === workerId)?.character;
    expect(of("builder1-aa11")).toEqual({ name: "Ada", mark: "★", expression: "inspector" });
    expect(of("builder2-aa11")).toBeNull();
  });

  describe("with everything in it", () => {
    const at = (time: string) => shownIn(SECOND, WHOLE.events, WHOLE.records, Date.parse(`2026-12-20T${time}+04:00`));
    const phases = timesOf(WHOLE).map((time) => shownIn(SECOND, WHOLE.events, WHOLE.records, time).reviews[0]?.phase).filter((phase, index, all) => phase !== all[index - 1]);

    it("takes item 1 through three reviews to its merge", () => {
      expect(phases).toEqual(["working", "made", "reading", "found", "returned", "fixing", "made", "reading", "found", "returned", "fixing", "made", "reading", "approved", "integrated"]);
    });

    it("counts the ranked vote without the candidate and the Judge the Coordinator went on without", () => {
      const { competition } = shownIn(SECOND, WHOLE.events, WHOLE.records, timesOf(WHOLE).at(-1) ?? 0);
      expect(competition).toMatchObject({ withdrawn: [4], resolution: { kind: "final", choice: { by: "vote", winner: 2 } } });
      expect(competition?.ballots.map(({ status }) => status)).toEqual(["shown", "shown", "shown", "shown", "shown", "leftOut"]);
      expect(competition?.candidates.map(({ eliminated }) => eliminated)).toEqual([null, null, 1]);
    });

    it("has nobody at work while its owner had stopped it, and says what they said", () => {
      expect(at("08:50:00").floor.pause).toMatchObject({ why: "owner", said: "Dinner; go on after eight" });
      expect(at("08:52:00").floor.pause).toBeNull();
    });

    it("gives every agent of an account one dispenser, the subagent through the Coordinator", () => {
      const { dispensers, draws } = at("08:38:10");
      expect(dispensers.map(({ provider }) => provider).toSorted()).toEqual(["claude", "codex"]);
      expect(draws.get("builder-ee55")?.dispenserId).toBe(draws.get("coordinator")?.dispenserId);
    });
  });
});
