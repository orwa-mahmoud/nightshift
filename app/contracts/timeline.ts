import type { AgentRole } from "./shifts.js";

/** One shift's timeline. The UI and the server read the path from here only. */
export const TIMELINE_PATH = "/api/projects/:projectId/shifts/:shiftId/timeline" as const;

/**
 * What a shift's records can place on a clock. The words a person reads for each kind live in the
 * UI; the title, when there is one, is the record's own.
 */
export const TIMELINE_KINDS = {
  start: "start",
  itemStarted: "item-started",
  itemFinished: "item-finished",
  /** The owner marked an open item of a paused shift as already done. */
  itemClosed: "item-closed",
  /** The owner took that mark back. */
  itemTakenBack: "item-taken-back",
  agentJoined: "agent-joined",
  agentEnded: "agent-ended",
  /** The item closed stopped, without being done. */
  itemStopped: "item-stopped",
  usageLimit: "usage-limit",
  revival: "revival",
  decisionParked: "decision-parked",
  decisionAnswered: "decision-answered",
  /** An item was added to the list after the shift started. */
  itemAdded: "item-added",
  /** An item's words or place on the list changed. */
  itemChanged: "item-changed",
  /** An item left the list for a draft or a plan. */
  itemMoved: "item-moved",
  /** An item was taken off the list. */
  itemRemoved: "item-removed",
  clockOut: "clock-out",
} as const;

/** Why an agent left an item before it was done. */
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
  /** For an agent's moment, what that agent is there for; null for every other moment. */
  readonly role: Exclude<AgentRole, "coordinator"> | null;
  /** The number of the candidate a Builder makes, or of a Judge, from 1; null for every other moment. */
  readonly number: number | null;
  /** An agent's end whose process exited with a failure status. */
  readonly failed: boolean;
  /** Why an agent left its item before it was done, when the records say; null for every other moment. */
  readonly left: LeaveReason | null;
  /** The agent's own words about why it left; null when it said none. For a list change, who made it. */
  readonly said: string | null;
  /** Where a moved item went; left out when there is none, for every other moment, and by a core that does not send it yet. */
  readonly wentTo?: { readonly kind: "draft" | "plan"; readonly id: string; readonly name: string };
}

/** A stretch of work at one item: who held it, on which agent and model, and for how long. */
export interface TimelineSeat {
  /** Epoch seconds it began. */
  readonly from: number;
  /** Epoch seconds it ended; null while the records name no end. */
  readonly to: number | null;
  readonly itemId: string;
  /** What the agent was there for; null for the Coordinator. */
  readonly role: TimelineEvent["role"];
  readonly number: number | null;
  readonly host: string;
  /** The connection of the host it ran on; null when the record names none, which is the host's default one. */
  readonly connection: string | null;
  /** Empty when the record names only the agent. */
  readonly model: string;
  /** A subagent of the Coordinator's own session held it, not an agent with records of its own. */
  readonly subagent: boolean;
  /** The character its assignment names, by its id and the name it had then, and nothing else of it; null for none. */
  readonly character: { readonly id: string; readonly name: string } | null;
}

/** How an agent that was noticed ended; `unknown` when only its going was seen. */
export const HELPER_ENDS = { finished: "finished", failed: "failed", unknown: "unknown" } as const;

/**
 * An agent that worked on the shift and is none of its Builders, Reviewers and Judges: one a command or
 * a script ran, one that answered a short question, or a subagent of a conversation nobody declared.
 */
export interface TimelineHelper {
  readonly id: string;
  /** Epoch seconds it began. */
  readonly from: number;
  /** Epoch seconds it ended; null while it works. */
  readonly to: number | null;
  /** Null while it works. */
  readonly ended: (typeof HELPER_ENDS)[keyof typeof HELPER_ENDS] | null;
  /** The item it worked at; null when nothing says which. */
  readonly itemId: string | null;
  readonly host: string;
  /** Null when its command named none. */
  readonly model: string | null;
  /** The kind of subagent it is, in its host's words; null for any other agent. */
  readonly name: string | null;
  /** What it was asked, on one line; null when that is not known. */
  readonly task: string | null;
  readonly subagent: boolean;
  /** Everything it read and wrote; null when its program does not tell. */
  readonly tokens: number | null;
  /** How many agents the record stands for. Left out by a core that does not send it yet. */
  readonly agents?: number;
}

/** What else a shift records about its items and its agents, besides the moments. */
export const RECORD_KINDS = { review: "review", competition: "competition", competitionStep: "competition-step", allowance: "allowance" } as const;

/** When something was recorded, at which item, and by whom: an agent by its role, number and item; the Coordinator with no role. */
export type RecordStamp = Pick<TimelineEvent, "id" | "at" | "itemId" | "role" | "number">;

/** What can happen in the review of an item's work. */
export const REVIEW_STEPS = {
  /** The item's work is done and waits to be read. */
  finished: "finished",
  asked: "asked",
  findings: "findings",
  changesRequested: "changesRequested",
  /** Somebody took the returned work up: whoever made it, or a replacement. */
  fixStarted: "fixStarted",
  fixed: "fixed",
  /** The new revision is read, by the same Reviewer or another. */
  askedAgain: "askedAgain",
  approved: "approved",
  integrated: "integrated",
  /** The review is over and gave no verdict. */
  ended: "ended",
  checkFailed: "checkFailed",
  mergeFailed: "mergeFailed",
  cancelled: "cancelled",
} as const;

/**
 * A step of an item's review, an event in the shift's log written where it happens: by the Reviewer's
 * commands for `findings`, `changesRequested` and `approved`, by the start of an agent for `asked`,
 * `askedAgain` and `fixStarted`, by its end for `fixed`, `ended` and `cancelled`, and by the merge for
 * `integrated`, `checkFailed` and `mergeFailed`. `finished` is never one: the moments say when the
 * Builder was done. A shift from before such events shows only what the moments say.
 */
export interface ReviewRecord {
  readonly kind: typeof RECORD_KINDS.review;
  readonly step: (typeof REVIEW_STEPS)[keyof typeof REVIEW_STEPS];
  /** The round of the review it belongs to, from 1. */
  readonly round?: number;
  /** What the work stood at: each repository, and its revision there. */
  readonly revisions?: Revisions;
  /** For findings: whether any is serious. */
  readonly serious?: boolean;
}

/** How a competition's winner is found, by the key its record writes. */
export const STRATEGIES = { coordinator: "coordinator", majority: "majority", ranked: "ranked" } as const;
export type Strategy = (typeof STRATEGIES)[keyof typeof STRATEGIES];

/** A single choice, or every candidate with the preferred one first. */
export type Vote = { readonly choice: number } | { readonly ranking: readonly number[] };

/** What a candidate's work stands at: each repository or file, and its revision there. */
export type Revisions = Readonly<Record<string, string>>;

/** A ballot as the competition's record holds it, without its time, which its step has. */
export type Ballot = Vote & {
  readonly judge: number;
  /** The candidates the Judge examined, at the revisions it read. */
  readonly examined: readonly { readonly number: number; readonly revisions: Revisions }[];
};

export const FINDINGS = { won: "won", noMajority: "no-majority", tiedLast: "tied-last", noValidBallots: "no-valid-ballots", notPutToVote: "not-put-to-vote" } as const;
export type Finding = (typeof FINDINGS)[keyof typeof FINDINGS];
export const AUTHORITIES = { verdict: "verdict", coordinator: "coordinator", owner: "owner" } as const;
export type Authority = (typeof AUTHORITIES)[keyof typeof AUTHORITIES];

export interface Round {
  readonly totals: readonly { readonly candidate: number; readonly votes: number }[];
  readonly eliminated: number | null;
  readonly transfers: readonly { readonly judge: number; readonly to: number }[];
}

/** What the count of the ballots came to, as the competition's record holds it. */
export interface Outcome {
  readonly finding: Finding;
  readonly winner: number | null;
  readonly tied: readonly number[];
  readonly authority: Authority;
  readonly needed: number | null;
  readonly rounds: readonly Round[];
  readonly missing: readonly number[];
  /** Ballots that do not count, each by its place among the recorded ballots, from 0. */
  readonly setAside: readonly { readonly ballot: number; readonly judge: number; readonly reason: string; readonly candidates: readonly number[] }[];
}

export const DECIDERS = { vote: "vote", coordinator: "coordinator", owner: "owner" } as const;
export type Decider = (typeof DECIDERS)[keyof typeof DECIDERS];

/** A result somebody named: the candidate taken, null for none, and the others whose parts are combined into it. */
export interface Choice {
  readonly by: Decider;
  readonly winner: number | null;
  readonly parts: readonly number[];
}

/** A result not yet final: what the vote favors, or what the Coordinator puts forward. */
export interface Recommendation extends Choice {
  readonly by: Exclude<Decider, "owner">;
}

/** A competition opened, or gained candidates or Judges. */
export interface CompetitionOpened {
  readonly kind: typeof RECORD_KINDS.competition;
  readonly strategy: Strategy;
  readonly candidates: readonly number[];
  readonly judges: readonly number[];
}

/**
 * What happened in a competition.
 *
 * - `presented`: the candidate was put before the Judges, at these revisions.
 * - `revised`: its work changed, so it has to be presented and voted on again.
 * - `withdrawn`: it is no longer eligible, or nobody could build it and the Coordinator goes on without it.
 * - `withoutJudge`: the Coordinator goes on without that Judge's vote on the candidates as they are.
 * - `ballot`: a Judge's vote was recorded.
 * - `counted`: the ballots recorded so far were counted.
 * - `recommended`: the Coordinator put a result before the owner.
 * - `verdict`: the final verdict. Only this one settles the competition.
 */
export type CompetitionHappening =
  | { readonly kind: "presented"; readonly candidate: number; readonly revisions: Revisions }
  | { readonly kind: "revised"; readonly candidate: number; readonly revisions: Revisions }
  | { readonly kind: "withdrawn"; readonly candidate: number }
  | { readonly kind: "withoutJudge"; readonly judge: number }
  | { readonly kind: "ballot"; readonly ballot: Ballot }
  | { readonly kind: "counted"; readonly outcome: Outcome }
  | { readonly kind: "recommended"; readonly choice: Recommendation }
  | { readonly kind: "verdict"; readonly choice: Choice };

/** What a host last said about a window of an allowance: it may be used, it is at its limit, or nothing was said. */
export const AVAILABILITY = { available: "available", limited: "limited", unknown: "unknown" } as const;
export type Availability = (typeof AVAILABILITY)[keyof typeof AVAILABILITY];

/** What a host said of an allowance, or that an agent draws on it. */
export interface AllowanceReading {
  readonly host: string;
  /** The connection the agent it was told to ran on; null when the records name none, which is the host's default one. */
  readonly connection: string | null;
  /** A digest that is the same for everyone signed in to one account; null when the host does not name one. */
  readonly account: string | null;
  /** Which of the account's independent limits it is; empty for the general one. */
  readonly limit: string;
  /** `five-hour`, `weekly`, `monthly`, `<n>-minutes` or `unspecified`; null when only the agent's draw was recorded. */
  readonly window: string | null;
  readonly remainingPercent: number | null;
  readonly resetsAt: string | null;
  readonly availability: Availability;
}

/** One record of a shift besides its moments. */
export type TimelineRecord = RecordStamp &
  (
    | ReviewRecord
    | CompetitionOpened
    | { readonly kind: typeof RECORD_KINDS.competitionStep; readonly step: CompetitionHappening }
    | { readonly kind: typeof RECORD_KINDS.allowance; readonly reading: AllowanceReading }
  );

export interface TimelineResponse {
  readonly projectId: string;
  readonly shiftId: string;
  readonly events: readonly TimelineEvent[];
  /** The shift's decisions as their records stand: notices are neither, and an ignored decision is answered. */
  readonly decisions: { readonly parked: number; readonly answered: number };
  /** Each item the punch list says comes after others, by id, with the ids of those items in the order written. */
  readonly after: Readonly<Record<string, readonly string[]>>;
  /** Who held each item and when, oldest first. */
  readonly seats: readonly TimelineSeat[];
  /** The agents noticed at work besides, the first to begin first; left out by a core that does not notice them. */
  readonly helpers?: readonly TimelineHelper[];
  /** What else was recorded, oldest first; none for a shift from before such records. */
  readonly records: readonly TimelineRecord[];
}
