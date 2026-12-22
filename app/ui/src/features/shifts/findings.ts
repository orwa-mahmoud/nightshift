import { FINDING_KINDS, type FindingKind, type ShiftDetail, type ShiftFinding } from "@contracts/shifts";
import { asksForNoChecks } from "@shared/records/shift-lines";

/** The group of the items nothing checked because no check was asked for: they are as they were meant to be, not in doubt. */
export const UNASKED = "unasked";

/** A group of a shift's summary as a person sees it. */
export type FindingGroup = FindingKind | typeof UNASKED;

/** The group `finding` belongs to in `shift`. An item with no receipt stays not verified: nothing says what was done. */
export const groupOf = (shift: Pick<ShiftDetail, "checking">, { kind, note }: Pick<ShiftFinding, "kind" | "note">): FindingGroup => (kind === FINDING_KINDS.unverified && note !== null && asksForNoChecks(shift) ? UNASKED : kind);

/** The words key of why an item is in its group, by what its records name about it. */
export const whyKey = (group: FindingGroup, note: string | null) => {
  if (group === UNASKED) return "review.why.unasked";
  if (group === FINDING_KINDS.finished) return "review.why.finished";
  if (group === FINDING_KINDS.failed) return note === null ? "review.why.stopped" : "review.why.failed";
  return note === null ? "review.why.noReceipt" : "review.why.unverified";
};
