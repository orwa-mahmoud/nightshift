import { describe, expect, it } from "vitest";
import { paceOf, playOn } from "../playback";
import { clockAt, lasting, RUN_ON_MS, untilNext } from "./timing";

describe("the scene's clock", () => {
  const viewer = { now: 1, passed: 0, reducedMotion: false };
  const times = [0, 60_000];

  it("stands where a person put it, whatever their own clock says", () => {
    const stands = { kind: "stands", at: 5_000, until: untilNext([5_000, 60_000], 5_000) } as const;
    expect(clockAt(stands, viewer)).toEqual(clockAt(stands, { ...viewer, now: 999_999 }));
    expect(clockAt(stands, viewer)).toMatchObject({ at: 5_000, still: false });
  });

  it("runs on past the last moment until what it began has come to its end, then keeps still", () => {
    const last = { kind: "stands", at: 60_000, until: untilNext(times, 60_000) } as const;
    const [halfway, over, later] = [RUN_ON_MS / 2, RUN_ON_MS, RUN_ON_MS * 5].map((passed) => clockAt(last, { ...viewer, passed }));
    expect(halfway).toMatchObject({ at: 60_000 + RUN_ON_MS / 2, still: false });
    expect(over).toMatchObject({ at: 60_000 + RUN_ON_MS, still: true });
    expect(later).toEqual(over);
  });

  it("never runs on into the next thing recorded", () => {
    const close = { kind: "stands", at: 0, until: untilNext([0, 2_000], 0) } as const;
    expect(clockAt(close, { ...viewer, passed: RUN_ON_MS }).at).toBeLessThan(2_000);
    const playing = { kind: "plays", at: 1_990, until: untilNext([0, 2_000], 1_990), pace: 1_000, times: [0, 2_000] } as const;
    expect(clockAt(playing, { ...viewer, passed: 50 }).at).toBeLessThan(2_000);
  });

  it("runs with the person's own clock while the shift is followed live", () => {
    expect(clockAt({ kind: "live" }, { ...viewer, now: 7_000 })).toEqual({ at: 7_000, pace: 1, still: false });
  });

  it("gives a gesture the stretch of the shift that plays while it lasts", () => {
    const clock = clockAt({ kind: "plays", at: 0, until: untilNext(times, 0), pace: paceOf(times, 0, "fast"), times }, viewer);
    expect(lasting(clock, 0.2)).toBeCloseTo(playOn(times, 0, 200, "fast"));
  });
});
