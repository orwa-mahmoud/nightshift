/** What closes a finding, as the snag log names it. */
export const FINDING_DISPOSITIONS = ["fixed", "ignored", "answered", "rejected-because", "accepted-tradeoff"] as const;
export type FindingDisposition = (typeof FINDING_DISPOSITIONS)[number];

/** One finding a snag log leaves open. The log gives it no id, so this one is worked out from its words. */
export interface OpenFinding {
  readonly id: string;
  readonly title: string;
  /** What the log says after the title, as Markdown. */
  readonly evidence: string;
  /** The day it was found, as `YYYY-MM-DD`; empty when the log gives none. */
  readonly day: string;
  /** The shift whose log holds it, by name; empty for the project's own log. */
  readonly shift: string;
  /** That shift's id, for its page; null when the shift has none. */
  readonly shiftId: string | null;
  /** The item it names, when the shift's list has it. */
  readonly item: { readonly id: string; readonly title: string } | null;
  /** The log's file, relative to the project. */
  readonly path: string;
}

export interface FindingsResponse {
  readonly findings: readonly OpenFinding[];
}

export interface CloseFindingRequest {
  readonly as: FindingDisposition;
  /** The commit, for `fixed`; the reason, for the others. */
  readonly note?: string;
}

/** The draft a finding was kept as. */
export interface FindingDraftResponse {
  readonly draftId: string;
}

export const FINDING_PATHS = {
  findings: "/api/projects/:projectId/findings",
  close: "/api/projects/:projectId/findings/:findingId/close",
  draft: "/api/projects/:projectId/findings/:findingId/draft",
} as const;
