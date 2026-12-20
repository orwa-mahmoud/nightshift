import type { REVIEW_STEPS } from "@contracts/timeline";
import type { ReviewFigure, ReviewScene, ReviewStep } from "./review-state";

type Kinds = keyof typeof REVIEW_STEPS;
/** When each step of the fixtures happens: far enough apart for each to be acted out at the live pace. */
export const STEP_MS = 10_000;

export const LEAD: ReviewFigure = { id: "lead", role: "coordinator", at: { x: -1, y: 0, z: 1 }, seatedSince: 0 };
export const MAKER: ReviewFigure = { id: "maker", role: "builder", at: { x: 0, y: 0, z: 1 }, seatedSince: 0 };
export const OTHER: ReviewFigure = { id: "other", role: "builder", at: { x: 2, y: 0, z: 1 }, seatedSince: 0 };
export const READER: ReviewFigure = { id: "reader", role: "reviewer", at: { x: 1, y: 0, z: 1 }, seatedSince: 0 };

/** Steps one after another, `STEP_MS` apart, the first at `STEP_MS`. */
export const stepsOf = (...steps: readonly ([Extract<Kinds, "finished" | "asked" | "fixStarted" | "fixed" | "askedAgain">, string] | ["findings", "serious" | "minor"] | [Exclude<Kinds, "finished" | "asked" | "fixStarted" | "fixed" | "askedAgain" | "findings">])[]): readonly ReviewStep[] =>
  steps.map((step, index): ReviewStep => {
    const at = (index + 1) * STEP_MS;
    if (step.length === 1) return { kind: step[0], at };
    if (step[0] === "findings") return { kind: step[0], at, serious: step[1] === "serious" };
    return { kind: step[0], at, by: step[1] };
  });

export const deskWith = (steps: readonly ReviewStep[], clock: number, more: Partial<ReviewScene> = {}): ReviewScene => ({
  figures: [LEAD, MAKER, OTHER, READER],
  paper: { at: { x: 0.5, y: 0.9, z: 1.6 }, turn: 0 },
  steps,
  clock,
  still: false,
  ...more,
});
