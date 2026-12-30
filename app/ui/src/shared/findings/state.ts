import type { FindingDisposition } from "@contracts/findings";
import { FINDING_DISPOSITIONS } from "@contracts/findings";

/** How a finding stands: open, closed one of the ways a log names, or closed in words of its own. */
export const FINDING_STATES = { open: "open", settled: "settled" } as const;
export type FindingState = FindingDisposition | (typeof FINDING_STATES)[keyof typeof FINDING_STATES];

/** The state the words of a disposition open with; `open` for a finding that has none. */
export const findingState = (disposition: string | null): FindingState => {
  if (disposition === null) return FINDING_STATES.open;
  const said = disposition.toLowerCase();
  return FINDING_DISPOSITIONS.find((word) => said.startsWith(word)) ?? FINDING_STATES.settled;
};

/** The colour of each state. */
export const FINDING_COLOURS: Readonly<Record<FindingState, string>> = {
  open: "orange",
  fixed: "teal",
  answered: "teal",
  "rejected-because": "gray",
  "accepted-tradeoff": "gray",
  ignored: "gray",
  settled: "gray",
};
