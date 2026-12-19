import { describe, expect, it } from "vitest";
import { paceOf, playOn } from "../playback";
import { clockAt, lasting } from "./timing";

describe("the scene's clock", () => {
  it("stands where a person put it, whatever their own clock says", () => {
    const stands = { kind: "stands", at: 5_000 } as const;
    expect(clockAt(stands, 1, false)).toEqual(clockAt(stands, 999_999, false));
    expect(clockAt(stands, 1, false)).toMatchObject({ at: 5_000, still: true });
  });

  it("runs with the person's own clock while the shift is followed live", () => {
    expect(clockAt({ kind: "live" }, 7_000, false)).toEqual({ at: 7_000, pace: 1, still: false });
  });

  it("gives a gesture the stretch of the shift that plays while it lasts", () => {
    const times = [0, 60_000];
    const clock = clockAt({ kind: "plays", at: 0, pace: paceOf(times, 0, "fast") }, 0, false);
    expect(lasting(clock, 0.2)).toBeCloseTo(playOn(times, 0, 200, "fast"));
  });
});
