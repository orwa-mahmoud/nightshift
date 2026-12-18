import type { RunRole } from "./runs.js";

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
  /** The item closed stopped, without being done. */
  itemStopped: "item-stopped",
  usageLimit: "usage-limit",
  revival: "revival",
  decisionParked: "decision-parked",
  decisionAnswered: "decision-answered",
  clockOut: "clock-out",
} as const;

/** Why a helper left an item before it was done. */
export const LEAVE_REASONS = { outOfUsage: "out-of-usage", signedOut: "signed-out", crashed: "crashed", stuck: "stuck", takenOff: "taken-off" } as const;
export type LeaveReason = (typeof LEAVE_REASONS)[keyof typeof LEAVE_REASONS];

export type TimelineKind = (typeof TIMELINE_KINDS)[keyof typeof TIMELINE_KINDS];

/** One moment, at the time the records give it. */
export interface TimelineEvent {
  readonly id: string;
  readonly kind: TimelineKind;
  readonly at: string;
  readonly itemId: string | null;
  readonly decisionId: string | null;
  readonly title: string | null;
  /** For a helper's moment, what that helper is there for; null for every other moment. */
  readonly role: Exclude<RunRole, "shift"> | null;
  /** The lane an attempt or a judge works, from 1; null for every other moment. */
  readonly lane: number | null;
  /** A helper's end whose worker exited with a failure status. */
  readonly failed: boolean;
  /** Why a helper left its item before it was done, when the records say; null for every other moment. */
  readonly left: LeaveReason | null;
  /** The agent's own words about why it left; null when it said none. */
  readonly said: string | null;
}

/** A stretch of work at one item: who held it, on which agent and model, and for how long. */
export interface TimelineSeat {
  /** Epoch seconds it began. */
  readonly from: number;
  /** Epoch seconds it ended; null while the records name no end. */
  readonly to: number | null;
  readonly itemId: string;
  /** What the helper was there for; null for the shift's own worker. */
  readonly role: TimelineEvent["role"];
  readonly lane: number | null;
  readonly host: string;
  /** Empty when the record names only the agent. */
  readonly model: string;
  /** A subagent of the coordinator's own session held it, not a worker of its own. */
  readonly subagent: boolean;
}

export interface TimelineResponse {
  readonly projectId: string;
  readonly runId: string;
  readonly events: readonly TimelineEvent[];
  /** The shift's decisions as their records stand: notices are neither, and an ignored decision is answered. */
  readonly decisions: { readonly parked: number; readonly answered: number };
  /** Each item the punch list says comes after others, by id, with the ids of those items in the order written. */
  readonly after: Readonly<Record<string, readonly string[]>>;
  /** Who held each item and when, oldest first. */
  readonly seats: readonly TimelineSeat[];
}
