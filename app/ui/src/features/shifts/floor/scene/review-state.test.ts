import { describe, expect, it } from "vitest";
import { deskWith, LEAD, MAKER, OTHER, READER, STEP_MS, stepsOf } from "./review.fixture";
import { momentOf, type ReviewMoment, type ReviewScene, type ReviewStep } from "./review-state";

const actionOf = (moment: ReviewMoment, id: string) => moment.acts.find((act) => act.id === id)?.action;
/** What is done by `seconds` after the step of that number, counted from 1. */
const afterStep = (steps: readonly ReviewStep[], number: number, seconds: number, more?: Partial<ReviewScene>): ReviewMoment => momentOf(deskWith(steps, number * STEP_MS + seconds * 1000, more));
/** Everything one figure does between two steps, in order. */
const playedBy = (id: string, steps: readonly ReviewStep[], number: number): readonly (string | undefined)[] => {
  const seen = Array.from({ length: 80 }, (_, tenth) => actionOf(afterStep(steps, number, tenth / 10), id));
  return seen.filter((action, index) => action !== seen[index - 1]);
};
const inHandOf = (moment: ReviewMoment): string | null => (moment.paper?.share === 1 && moment.paper.to.on === "hand" ? moment.paper.to.id : null);

const FIRST_ROUND = stepsOf(["finished", "maker"], ["asked", "reader"], ["approved"], ["integrated"]);
const CORRECTED = stepsOf(["finished", "maker"], ["asked", "reader"], ["findings", "serious"], ["changesRequested"], ["fixStarted", "other"], ["fixed", "other"], ["askedAgain", "reader"], ["findings", "minor"], ["changesRequested"], ["fixStarted", "other"], ["fixed", "other"], ["askedAgain", "reader"], ["approved"], ["integrated"]);

describe("a review at a desk", () => {
  it("approved on the first round is read, stamped and then collected by the Coordinator", () => {
    expect(playedBy(READER.id, FIRST_ROUND, 2)).toEqual(["don", "read"]);
    expect(playedBy(READER.id, FIRST_ROUND, 3)).toEqual(["stamp", "thumbsUp"]);
    expect([afterStep(FIRST_ROUND, 2, 5).stamped, afterStep(FIRST_ROUND, 3, 0).stamped, afterStep(FIRST_ROUND, 3, 5).stamped]).toEqual([false, false, true]);
    expect(inHandOf(afterStep(FIRST_ROUND, 3, 5))).toBeNull();
    expect(inHandOf(afterStep(FIRST_ROUND, 4, 5))).toBe(LEAD.id);
  });

  it("goes round again for every correction, and each new revision starts clean", () => {
    const end = afterStep(CORRECTED, 14, 5);
    expect([end.state.revision, end.state.round, end.state.phase]).toEqual([3, 3, "integrated"]);
    expect([4, 6, 8, 11].map((step) => afterStep(CORRECTED, step, 5).noted)).toEqual([true, false, true, false]);
    expect(CORRECTED.slice(0, 12).some((_, index) => afterStep(CORRECTED, index + 1, 5).stamped)).toBe(false);
  });

  it("makes more of a serious finding than of a minor one", () => {
    expect(playedBy(READER.id, CORRECTED, 3)).toContain("exasperated");
    expect(playedBy(MAKER.id, CORRECTED, 3)).toEqual(["scratch"]);
    expect(playedBy(READER.id, CORRECTED, 8)).toEqual(["point"]);
    expect(playedBy(OTHER.id, CORRECTED, 8)).toEqual(["watch"]);
  });

  it("hands the paper back to whoever made it, and a replacement takes it from there", () => {
    expect(inHandOf(afterStep(CORRECTED, 4, 5))).toBe(MAKER.id);
    expect(actionOf(afterStep(CORRECTED, 5, 5), OTHER.id)).toBe("fix");
    expect(afterStep(CORRECTED, 7, 5).state.makerId).toBe(OTHER.id);
    // The second time it is the replacement's own work that comes back.
    expect(inHandOf(afterStep(CORRECTED, 9, 5))).toBe(OTHER.id);
  });

  it("leaves the returned paper on the desk when its maker is gone", () => {
    const moment = afterStep(CORRECTED, 4, 5, { figures: [LEAD, READER] });
    expect(moment.paper?.to).toEqual({ on: "desk" });
    expect(moment.acts.map((act) => act.id)).toEqual([READER.id]);
  });

  it("gives a Reviewer still on its way no part until it sits down", () => {
    const late = { figures: [LEAD, MAKER, { ...READER, seatedSince: 2 * STEP_MS + 3000 }] };
    expect(actionOf(afterStep(FIRST_ROUND, 2, 2, late), READER.id)).toBeUndefined();
    expect(afterStep(FIRST_ROUND, 2, 2, late).glasses).toBeNull();
    expect(actionOf(afterStep(FIRST_ROUND, 2, 3.1, late), READER.id)).toBe("don");
    expect(actionOf(afterStep(FIRST_ROUND, 2, 5, late), READER.id)).toBe("read");
  });

  it.each([["ended", "ended"], ["cancelled", "cancelled"], ["checkFailed", "failed"]] as const)("never shows a review that was %s as approved or merged", (kind, sign) => {
    const steps = stepsOf(["finished", "maker"], ["asked", "reader"], [kind]);
    for (const still of [true, false]) {
      const moment = afterStep(steps, 3, 5, { still });
      expect([moment.stamped, inHandOf(moment), moment.sign]).toEqual([false, null, sign]);
      expect(moment.acts.map((act) => act.action)).not.toContain("thumbsUp");
    }
  });

  it("collects work nobody reviewed without a stamp", () => {
    const steps = stepsOf(["finished", "maker"], ["integrated"]);
    const moment = afterStep(steps, 2, 5);
    expect([moment.stamped, inHandOf(moment), moment.state.round]).toEqual([false, LEAD.id, 0]);
  });

  it("keeps an approval when the merge fails, with the paper still on the desk until a later merge succeeds", () => {
    const steps = stepsOf(["finished", "maker"], ["asked", "reader"], ["approved"], ["mergeFailed"], ["integrated"]);
    const failed = afterStep(steps, 4, 5);
    expect([failed.stamped, failed.sign, inHandOf(failed)]).toEqual([true, "failed", null]);
    const merged = afterStep(steps, 5, 5);
    expect([merged.stamped, merged.sign, inHandOf(merged)]).toEqual([true, null, LEAD.id]);
  });

  it("keeps merged work merged when the session closes afterwards", () => {
    const steps = stepsOf(["finished", "maker"], ["asked", "reader"], ["approved"], ["integrated"], ["cancelled"]);
    expect(afterStep(steps, 5, 5).state.phase).toBe("integrated");
  });

  it("settles on the last of many quick steps", () => {
    const quick = CORRECTED.map((step, index) => ({ ...step, at: STEP_MS + index * 20 }));
    const last = STEP_MS + (quick.length - 1) * 20;
    expect(momentOf(deskWith(quick, last)).state.phase).toBe("integrated");
    expect(inHandOf(momentOf(deskWith(quick, last + 5000)))).toBe(LEAD.id);
  });

  it("shows findings before the hand-back, and the stamp before the collecting, when both were recorded at one moment", () => {
    const at = STEP_MS;
    const returned = [...stepsOf(["finished", "maker"]).map((step) => ({ ...step, at: 0 })), { kind: "asked", at: 1, by: "reader" }, { kind: "findings", at, serious: false }, { kind: "changesRequested", at }] as const;
    expect(playedBy(READER.id, returned, 1)).toEqual(["point", "hand", "watch"]);
    const merged = [{ kind: "finished", at: 0, by: "maker" }, { kind: "asked", at: 1, by: "reader" }, { kind: "approved", at }, { kind: "integrated", at }] as const;
    expect(playedBy(READER.id, merged, 1)).toEqual(["stamp", "watch"]);
    expect(inHandOf(afterStep(merged, 1, 5))).toBe(LEAD.id);
  });

  it("is the same whatever order the steps come in, and when one comes twice", () => {
    const again = [...CORRECTED, ...CORRECTED].reverse();
    for (const number of CORRECTED.keys()) expect(afterStep(again, number + 1, 0.7)).toEqual(afterStep(CORRECTED, number + 1, 0.7));
  });

  it("is already settled, with nothing moving, when it is shown still", () => {
    for (const number of FIRST_ROUND.keys()) {
      const moment = afterStep(FIRST_ROUND, number + 1, 0, { still: true });
      expect(moment.acts.every((act) => act.share === 1 && act.held === 0)).toBe(true);
      expect(moment.paper?.share).toBe(1);
    }
    expect(afterStep(FIRST_ROUND, 3, 0, { still: true }).stamped).toBe(true);
    expect(inHandOf(afterStep(FIRST_ROUND, 4, 0, { still: true }))).toBe(LEAD.id);
  });

  it("acts a step out in the same time on screen however fast the shift is played", () => {
    const live = momentOf(deskWith(FIRST_ROUND, 3 * STEP_MS + 600));
    const fast = momentOf(deskWith(FIRST_ROUND, 3 * STEP_MS + 6000, { pace: 10_000 }));
    expect(fast.acts).toEqual(live.acts);
  });
});
