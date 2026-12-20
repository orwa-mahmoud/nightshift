import type { ShiftItem } from "@contracts/shifts";
import type { TimelineEvent, TimelineRecord, TimelineResponse } from "@contracts/timeline";
import { describe, expect, it } from "vitest";
import { activityOf, type AllowanceNames, energyAt } from "./activity";
import { castOf } from "./cast";
import { tagOf } from "./characters";
import { floorAt, withLive } from "./replay";
import { competitionAt } from "./scene/competition-state";
import { reviewAt } from "./scene/review-state";
import { seatingAt, seatingOf } from "./seating";
import { stageAt } from "./stage";
import answered from "./stand-in-shift.fixture.json";

/**
 * A timeline as the core answered it for a shift that ran: two stand-in Codex Builders of one account
 * made the candidates of item 1, three stand-in Judges voted 2 to 1, and a Claude Builder met its weekly
 * limit on item 2 and was gone.
 */
const SHIFT = answered as unknown as TimelineResponse;
const ITEMS = ["aa11", "bb22"].map((id, index): ShiftItem => ({ number: index + 1, id, title: id, state: "open", receiptId: null, criteria: [], builder: null }));
const NAMES: AllowanceNames = { allowance: (host, number) => `${host}${String(number ?? "")}`, window: (limit, window) => `${limit}${window}` };
const timeOf = ({ at }: { readonly at: string }): number => Date.parse(at);
const TIMES = [...new Set([...SHIFT.events, ...SHIFT.records].map(timeOf))].sort((left, right) => left - right);
const LAST = TIMES.at(-1) ?? 0;

/** All the Floor shows of a moment, whatever part of it is drawn. */
const shownAt = (events: readonly TimelineEvent[], records: readonly TimelineRecord[], at: number) => {
  const { reviews, competitions, ...activity } = activityOf(events, records, SHIFT.seats);
  const { dispensers, draws } = energyAt({ reviews, competitions, ...activity }, at, NAMES);
  const competition = competitions.get("aa11");
  return {
    floor: floorAt(ITEMS, events, at),
    seating: seatingAt(seatingOf(events), at),
    competition: !competition?.candidates.some(({ since }) => since <= at) ? null : competitionAt(competition, { at, gesture: 1 }),
    review: reviewAt(reviews.get("bb22") ?? [], at),
    dispensers,
    draws,
  };
};

describe("a shift that ran", () => {
  it("shows the same at every moment while it goes on, after a reconnect, sought back to and from its archive", () => {
    expect(TIMES.length).toBeGreaterThan(5);
    for (const at of TIMES) {
      const until = <T extends { readonly at: string }>(all: readonly T[]): readonly T[] => all.filter((one) => timeOf(one) <= at);
      const [events, records] = [until(SHIFT.events), until(SHIFT.records)];
      const archived = shownAt(SHIFT.events, SHIFT.records, at);
      expect(shownAt(events, records, at)).toEqual(archived);
      // What was missed comes late, and what was heard already comes again.
      const back = withLive(events.slice(0, events.length / 2), events);
      expect(shownAt(back, [...records, ...records], at)).toEqual(archived);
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
});
