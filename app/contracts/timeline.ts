/** One shift's timeline. The UI and the server read the path from here only. */
export const TIMELINE_PATH = "/api/projects/:projectId/runs/:runId/timeline" as const;

/**
 * What a shift's records can place on a clock. The words a person reads for each kind live in the
 * UI; the title, when there is one, is the record's own.
 */
export const TIMELINE_KINDS = {
  start: "start",
  itemStarted: "item-started",
  itemFinished: "item-finished",
  helperJoined: "helper-joined",
  helperEnded: "helper-ended",
  usageLimit: "usage-limit",
  revival: "revival",
  decisionParked: "decision-parked",
  decisionAnswered: "decision-answered",
  clockOut: "clock-out",
} as const;

export type TimelineKind = (typeof TIMELINE_KINDS)[keyof typeof TIMELINE_KINDS];

/** One moment, at the time the records give it. */
export interface TimelineEvent {
  readonly id: string;
  readonly kind: TimelineKind;
  readonly at: string;
  readonly itemId: string | null;
  readonly decisionId: string | null;
  readonly title: string | null;
}

export interface TimelineResponse {
  readonly projectId: string;
  readonly runId: string;
  readonly events: readonly TimelineEvent[];
  /** The shift's decisions as their records stand: notices are neither, and an ignored decision is answered. */
  readonly decisions: { readonly parked: number; readonly answered: number };
}
