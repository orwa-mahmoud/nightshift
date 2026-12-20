import { Vector3 } from "three";
import { describe, expect, it } from "vitest";
import { sideBySide, STANDING_GAP } from "./choreography";

describe("where figures stand", () => {
  it("stands figures side by side round a place, each a step from the next", () => {
    const places = sideBySide(new Vector3(2, 0, 1), 3);
    expect(places.map((place) => place.x)).toEqual([2 - STANDING_GAP, 2, 2 + STANDING_GAP]);
    expect(places[0]?.distanceTo(places[1] ?? new Vector3())).toBeCloseTo(STANDING_GAP);
  });
});
