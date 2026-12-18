import { Vector3 } from "three";
import { describe, expect, it } from "vitest";
import { type Delivery, lineOf, lineUp, sideBySide, STANDING_GAP } from "./choreography";

const delivery = (from: string, itemId: string): Delivery => ({ from, to: "lead", itemId });
const GROUND = { head: new Vector3(0, 0, 5), path: 0.15, side: 0.8, aisle: 1 } as const;

describe("papers brought to one desk", () => {
  it("lets each bringer step up only once the one before it has been read, and keeps each paper off the desk until it is", () => {
    const first = delivery("grok", "a1");
    const second = delivery("gpt", "b2");
    const { at } = lineUp([], [first, second]);
    const line = at.get("lead");
    if (line === undefined) throw new Error("no line formed at the desk");
    expect([line.isTurn(first), line.isTurn(second)]).toEqual([true, false]);
    line.hand(first);
    expect(line.isTurn(second)).toBe(false);
    expect(line.unread).toEqual(["a1", "b2"]);
    line.read(first);
    expect(line.isTurn(second)).toBe(true);
    expect(line.unread).toEqual(["b2"]);
    line.read(second);
    expect(line.done).toBe(true);
  });

  it("puts a paper that comes while others are still waiting at the end of their line, in a place of its own", () => {
    const first = delivery("grok", "a1");
    const second = delivery("gpt", "b2");
    const late = delivery("gemini", "c3");
    const { lines } = lineUp([], [first, second]);
    lines[0]?.read(first);
    const { lines: after, at } = lineUp(lines, [late]);
    const line = at.get("lead");
    expect(after).toHaveLength(1);
    expect(line).toBe(lines[0]);
    // The second still waits in the first place behind the head, so the late one takes the next.
    expect([line?.placeOf(second), line?.placeOf(late)]).toEqual([1, 2]);
    expect(line?.isTurn(late)).toBe(false);
  });

  it("holds nobody up once it is ended", () => {
    const first = delivery("grok", "a1");
    const second = delivery("gpt", "b2");
    const line = lineUp([], [first, second]).at.get("lead");
    line?.end();
    expect([line?.isTurn(second), line?.isHanded(first), line?.isRead(second), line?.unread, line?.done]).toEqual([true, true, true, [], true]);
  });
});

describe("where figures stand", () => {
  const apart = (places: readonly Vector3[]): number => Math.min(...places.flatMap((place, index) => places.slice(index + 1).map((other) => place.distanceTo(other))));

  it("gives everyone in a line a place of their own, off the walkway, even when it runs on along the aisle", () => {
    const places = lineOf(GROUND, 8);
    expect(apart([GROUND.head, ...places.map((place) => place.at)])).toBeGreaterThanOrEqual(STANDING_GAP - 1e-9);
    for (const place of places) {
      expect(place.at.distanceTo(place.approach)).toBeGreaterThan(0.5);
      expect(place.onward.at(-1)?.equals(GROUND.head)).toBe(true);
    }
    expect(places.some((place) => place.at.z < GROUND.aisle)).toBe(true);
  });

  it("stands figures side by side round a place, each a step from the next", () => {
    const places = sideBySide(new Vector3(2, 0, 1), 3);
    expect(places.map((place) => place.x)).toEqual([2 - STANDING_GAP, 2, 2 + STANDING_GAP]);
    expect(apart(places)).toBeCloseTo(STANDING_GAP);
  });
});
