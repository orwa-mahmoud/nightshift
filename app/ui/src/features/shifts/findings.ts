import { FINDING_KINDS, type FindingKind, type ShiftDetail, type ShiftFinding } from "@contracts/shifts";
import { asksForNoChecks } from "@shared/records/shift-lines";

/** What the summary of `shift` says to a person. Where they asked for no checks, one that did not run is nothing to tell them. */
export const toldFindings = (shift: Pick<ShiftDetail, "checking" | "review">): readonly ShiftFinding[] =>
  asksForNoChecks(shift) ? shift.review.findings.filter(({ kind }) => kind !== FINDING_KINDS.unverified) : shift.review.findings;

/** The words key of why an item is in its group, by what its records name about it. */
export const whyKey = (kind: FindingKind, note: string | null) => {
  if (kind === FINDING_KINDS.finished) return "review.why.finished";
  if (kind === FINDING_KINDS.failed) return note === null ? "review.why.stopped" : "review.why.failed";
  return "review.why.unverified";
};
