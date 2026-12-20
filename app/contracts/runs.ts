import type { Seat } from "./agents.js";
import type { RunChecks } from "./plans.js";
import type { ItemState } from "./punch-list.js";

export { ITEM_STATES, type ItemState } from "./punch-list.js";

/** Paths the runs area serves. The UI and the server read them from here only. */
export const RUN_PATHS = {
  runs: "/api/projects/:projectId/runs",
  /** POST: the person leaves the project's plan room, so a shift may start. */
  leavePlanRoom: "/api/projects/:projectId/plan-room/leave",
  run: "/api/projects/:projectId/runs/:runId",
  receipt: "/api/projects/:projectId/runs/:runId/receipts/:receiptId",
  /** The commands observed for the item a receipt belongs to. */
  receiptCommands: "/api/projects/:projectId/runs/:runId/receipts/:receiptId/commands",
  /** One review action on the receipt's item: a comment, an acceptance, or sending it back. */
  receiptReview: "/api/projects/:projectId/runs/:runId/receipts/:receiptId/review",
  /** POST an `AttemptChoice`: the person's choice among the attempts at one item. */
  itemAttempts: "/api/projects/:projectId/runs/:runId/items/:itemId/attempts",
  /** A portion of what one of the run's commands printed; `offset` and `limit` count characters. */
  commandOutput: "/api/projects/:projectId/runs/:runId/commands/:callId/output",
  stop: "/api/projects/:projectId/runs/:runId/stop",
  /** POST an `ExtendRequest`: move a running shift's deadline later. The person's own click (`PERSON_CLICK_HEADER`) does it at once; any other call is answered `waiting`, and the person accepts it at `waitingChange`. */
  extend: "/api/projects/:projectId/runs/:runId/extend",
  /** POST a `RuleChangeRequest`: set one rule for the shift or for its project; a click and any other call are told apart as for `extend`. */
  rule: "/api/projects/:projectId/runs/:runId/rule",
  /** POST a `WaitingChangeAnswer`: the person's own click accepts or declines a change an agent asked for. */
  waitingChange: "/api/projects/:projectId/runs/:runId/changes/:changeId",
  /** POST a `WatchmanRequest`: arm the watchman of a running shift that has none. */
  watchman: "/api/projects/:projectId/runs/:runId/watchman",
  message: "/api/projects/:projectId/runs/:runId/messages",
  diff: "/api/projects/:projectId/runs/:runId/diff",
  image: "/api/projects/:projectId/runs/:runId/images/*",
  /** A Markdown record of the project as the file it is, by its path inside the records folder. */
  recordFile: "/api/projects/:projectId/record-files/*",
} as const;

/** The images a run serves from its receipts folder, by file extension. Nothing else is served as a file. */
export const RECEIPT_IMAGE_TYPES = {
  svg: "image/svg+xml",
  png: "image/png",
  jpg: "image/jpeg",
  jpeg: "image/jpeg",
  gif: "image/gif",
  webp: "image/webp",
} as const;

/** The largest receipt image the server sends. */
export const RECEIPT_IMAGE_MAX_BYTES = 20 * 1024 * 1024;

export const RUN_PLACES = {
  live: "live",
  filed: "filed",
} as const;

export type RunPlace = (typeof RUN_PLACES)[keyof typeof RUN_PLACES];

export const RUN_ROLES = {
  shift: "shift",
  helper: "helper",
  review: "review",
  /** One lane of an item's several attempts. */
  attempt: "attempt",
  /** One of the models that judge an item's attempts. */
  judge: "judge",
} as const;

export type RunRole = (typeof RUN_ROLES)[keyof typeof RUN_ROLES];

/** The same states `ns status` reports for a run, plus a filed run that has left the live folder. */
export const RUN_STATES = {
  armed: "armed",
  stopped: "stopped",
  ended: "ended",
  notArmed: "not-armed",
} as const;

export type RunState = (typeof RUN_STATES)[keyof typeof RUN_STATES];

/** What a file in a run's receipts folder is: an item's receipt, the shift's morning page, or another page the shift keeps there. */
export const RECEIPT_KINDS = {
  receipt: "receipt",
  morning: "morning",
  page: "page",
} as const;

export type ReceiptKind = (typeof RECEIPT_KINDS)[keyof typeof RECEIPT_KINDS];

/**
 * How one gate check stands. Pending: its item is still open and no attempt is recorded. Not
 * verified: its item is closed and no attempt is recorded. Neither ever reads as passed.
 */
export const CHECK_RESULTS = {
  passed: "passed",
  failed: "failed",
  skipped: "skipped",
  pending: "pending",
  unavailable: "unavailable",
  notVerified: "not-verified",
} as const;

export type CheckResult = (typeof CHECK_RESULTS)[keyof typeof CHECK_RESULTS];

/** What a run's summary says about an item or a decision. */
export const FINDING_KINDS = {
  finished: "finished",
  failed: "failed",
  needsDecision: "needs-decision",
  unverified: "unverified",
} as const;

export type FindingKind = (typeof FINDING_KINDS)[keyof typeof FINDING_KINDS];

export const EVIDENCE_KINDS = {
  finding: "finding",
  file: "file",
} as const;

export type EvidenceKind = (typeof EVIDENCE_KINDS)[keyof typeof EVIDENCE_KINDS];

export const RUN_OUTCOMES = {
  started: "started",
  stopped: "stopped",
  sent: "sent",
  /** A watchman watches the shift. */
  watched: "watched",
  changed: "changed",
  /** The change waits for the person's click; the answer carries it as `change`. */
  waiting: "waiting",
  declined: "declined",
} as const;

export type RunOutcome = (typeof RUN_OUTCOMES)[keyof typeof RUN_OUTCOMES];

/** Codes for a run action that did not change the records. */
export const RUN_ERROR_CODES = {
  invalidAction: "invalid-run-action",
  pluginMissing: "plugin-missing",
  actionFailed: "run-action-failed",
  /** The project's plan room is open, and a shift never starts over it. */
  planRoomOpen: "plan-room-open",
  /** The agent works only in folders the person trusts, and nobody trusted this one yet; a start with `trustFolder` says they do. */
  folderUntrusted: "folder-untrusted",
  /** Only the person's own click does this. */
  notByPerson: "not-by-person",
} as const;

export const WAITING_CHANGES = { extend: "extend", rule: "rule" } as const;

/** A change of a running shift an agent asked for, until the person accepts or declines it. */
export type WaitingChange = {
  readonly id: string;
  /** The change in one English sentence, as agents and the shift's log name it. */
  readonly question: string;
  /** Epoch seconds. */
  readonly at: number;
} & (
  | { readonly kind: typeof WAITING_CHANGES.extend; readonly hours: number | null; readonly until: string | null }
  | { readonly kind: typeof WAITING_CHANGES.rule; readonly rule: string; readonly value: string | null; readonly scope: "shift" | "project" }
);

export interface WaitingChangeAnswer {
  readonly accept: boolean;
}


/** Token counts as the plugin's usage segments record them. */
export interface TokenCount {
  readonly input: number;
  readonly cacheWrite: number;
  readonly cacheRead: number;
  readonly output: number;
  readonly reasoning: number;
}

export interface RunModel {
  readonly host: string;
  readonly model: string;
}

/** Working and paused seconds summed from the receipt session lines. */
export interface RunTime {
  readonly workingSeconds: number;
  readonly pausedSeconds: number;
}

export interface RunItem {
  readonly number: number;
  readonly id: string;
  readonly title: string;
  readonly state: ItemState;
  readonly receiptId: string | null;
  /** Its definition of done as numbered criteria, in order; empty for an item written as prose. */
  readonly criteria: readonly string[];
  /** Who the list says builds it; null when it leaves that to the coordinator. */
  readonly worker: Seat | null;
}

/** What a comment on a receipt is: a note is kept and answered by nobody, a question is answered by the agent, a request is work on the item. */
export const COMMENT_KINDS = { note: "note", question: "question", request: "request" } as const;
export type CommentKind = (typeof COMMENT_KINDS)[keyof typeof COMMENT_KINDS];

/** How a finished item stands in review, from the last thing decided about it. */
export const REVIEW_STANDINGS = { waiting: "waiting", reviewed: "reviewed", sentBack: "sent-back" } as const;
export type ReviewStanding = (typeof REVIEW_STANDINGS)[keyof typeof REVIEW_STANDINGS];

/** Where a sent-back item's revision goes: first for the next shift, into a plan, or into the shift that is running. */
export const REVISION_PLACES = { next: "next", plan: "plan", now: "now" } as const;
export type RevisionPlace = (typeof REVISION_PLACES)[keyof typeof REVISION_PLACES];

export interface CommentReply {
  readonly at: string;
  /** The commit that resolved the comment; empty when none did. */
  readonly commit: string;
  readonly text: string;
}

export interface ReceiptComment {
  readonly id: string;
  readonly kind: CommentKind;
  readonly by: string;
  readonly at: string;
  /** What it is about: the receipt's section, and the line in it when one was picked. */
  readonly on: string;
  readonly text: string;
  /** Whether it still waits for the agent: a question or a request with no reply. */
  readonly open: boolean;
  readonly replies: readonly CommentReply[];
}

export type ReviewVerdict =
  | { readonly verdict: "accepted"; readonly by: string; readonly at: string }
  | {
      readonly verdict: "sent-back";
      readonly by: string;
      readonly at: string;
      readonly reason: string;
      /** Where the revision went, in words. */
      readonly to: string;
      /** The id of the item that revises this one. */
      readonly revision: string;
    };

/** One item's review record: what was said about its receipt, and what was decided, in order. */
export interface ItemReview {
  readonly itemId: string;
  readonly receiptId: string;
  readonly standing: ReviewStanding;
  /** How many of its comments still wait for the agent. */
  readonly open: number;
  readonly comments: readonly ReceiptComment[];
  readonly verdicts: readonly ReviewVerdict[];
}

/** One review action on a receipt's item. `by` names who acts; left out, the Git user name does. */
export type ReviewAction =
  | { readonly action: "comment"; readonly kind: CommentKind; readonly on: string; readonly text: string; readonly by?: string }
  | { readonly action: "accept"; readonly by?: string }
  | { readonly action: "send-back"; readonly reason: string; readonly to?: RevisionPlace; readonly plan?: string; readonly place?: number; readonly by?: string };

export interface ReviewResponse {
  readonly review: ItemReview | null;
}

/** How a receipt answers one done criterion. `not-checked` is also what an answer with no proof counts as. */
export const CRITERION_ANSWERS = { met: "met", notMet: "not-met", notChecked: "not-checked" } as const;
export type CriterionAnswer = (typeof CRITERION_ANSWERS)[keyof typeof CRITERION_ANSWERS];

export interface ReceiptLink {
  readonly id: string;
  readonly itemId: string | null;
  readonly path: string;
  readonly kind: ReceiptKind;
}

/** One recorded run of a check. */
export interface CheckAttempt {
  /** Epoch seconds. */
  readonly at: number;
  readonly result: CheckResult;
  readonly exit: number | null;
  /** Why it ran, as the record says. */
  readonly reason: string;
}

/** One gate check of one item, or of the shift as a whole when `itemId` is null, with every attempt oldest first. */
export interface GateCheck {
  readonly command: string;
  readonly itemId: string | null;
  readonly result: CheckResult;
  readonly attempts: readonly CheckAttempt[];
}

/** One line of a run's summary, linked to the record it is about. */
export interface RunFinding {
  readonly kind: FindingKind;
  readonly itemId: string | null;
  readonly receiptId: string | null;
  readonly decisionId: string | null;
  readonly title: string;
  /** What the record says about it, as written; null when it says nothing more. */
  readonly note: string | null;
}

/** What finished, what failed, what waits for a decision and what no check covered, and the receipts to read first. */
export interface RunReview {
  readonly findings: readonly RunFinding[];
  /** Receipt ids, first to last. */
  readonly first: readonly string[];
  /** True when that order is the run's own, from its morning page. */
  readonly recordedOrder: boolean;
}

export interface EvidenceLink {
  readonly id: string;
  readonly path: string;
  readonly kind: EvidenceKind;
}

export interface SnagEntry {
  readonly text: string;
}

export interface SnagFilePointer {
  readonly label: string;
  readonly path: string;
}

export interface SnagLog {
  readonly path: string;
  readonly entries: readonly SnagEntry[];
  readonly filed: SnagFilePointer | null;
}

/** Who wrote a message in a run's thread: the person through `ns send-message`, or the shift's worker. */
export const MESSAGE_SENDERS = { owner: "owner", worker: "worker" } as const;
export type MessageSender = (typeof MESSAGE_SENDERS)[keyof typeof MESSAGE_SENDERS];

export interface RunMessage {
  readonly from: MessageSender;
  /** The local time the heading records, as written. */
  readonly time: string;
  readonly text: string;
}

export interface MessageThread {
  readonly path: string;
  readonly messages: readonly RunMessage[];
}

export interface ShiftLog {
  readonly path: string;
  readonly lines: readonly string[];
}

export interface RunSummary {
  readonly id: string;
  readonly place: RunPlace;
  /** The archive folder a filed run is in, as the project's layout named it; null for a live run. */
  readonly archive: string | null;
  /** The date that folder's name opens with; null for a live run or a folder named without one. */
  readonly filedOn: string | null;
  readonly role: RunRole;
  /** The lane an attempt or a judge works, from 1; null for every other run. */
  readonly lane: number | null;
  readonly parentId: string | null;
  readonly itemId: string | null;
  readonly state: RunState;
  readonly title: string;
  readonly open: number;
  readonly ticked: number;
  readonly stopped: number;
  readonly openItemId: string | null;
  readonly tokens: TokenCount;
  readonly models: readonly RunModel[];
  readonly time: RunTime;
}

export interface RunChecking {
  readonly checks: RunChecks;
  /** When one of them last ran, as an ISO time. */
  readonly lastRanAt: string | null;
  /** How many items were done since. */
  readonly itemsSince: number;
  readonly due: boolean;
}

/** Whether a running shift is brought back when its session stops: a watchman watches it, none does, or its rules turn the watchman off. */
export const SHIFT_WATCH = { watched: "watched", unwatched: "unwatched", off: "off" } as const;
export type ShiftWatch = (typeof SHIFT_WATCH)[keyof typeof SHIFT_WATCH];

/** Why a shift left its work with items still to do: its owner stopped it, its deadline passed, it stood still, what was left reached its budget, its session ended by itself, or nothing worked on it while the computer slept or the session sat still. */
export const PAUSE_REASONS = {
  owner: "owner",
  deadline: "deadline",
  stalled: "stalled",
  budget: "budget",
  brokeOff: "broke-off",
  quiet: "quiet",
} as const;
export type PauseReason = (typeof PAUSE_REASONS)[keyof typeof PAUSE_REASONS];

/** One pause of a shift. */
export interface ShiftPause {
  /** When it began, as an ISO time. */
  readonly from: string;
  /** When the first work after it came; null while there is none. */
  readonly to: string | null;
  readonly why: PauseReason;
  /** What the owner said as they stopped it. */
  readonly said: string | null;
}

/** A shift from its first start on, across every pause. */
export interface ShiftHistory {
  readonly startedAt: string | null;
  readonly finishedAt: string | null;
  /** From the start to the end, to the pause that stands, or to now; null for a shift that never started. */
  readonly elapsedSeconds: number | null;
  /** How much of that it was paused. */
  readonly pausedSeconds: number | null;
  readonly pauses: readonly ShiftPause[];
}

export interface RunDetail extends RunSummary {
  /** Only on a shift: its agents share it. */
  readonly history?: ShiftHistory;
  /** How it is watched, as `ns status` and `ns doctor` say it; only on a shift that is running. */
  readonly watch?: ShiftWatch;
  readonly items: readonly RunItem[];
  readonly receipts: readonly ReceiptLink[];
  readonly evidence: readonly EvidenceLink[];
  readonly snags: SnagLog | null;
  readonly messages: MessageThread | null;
  readonly shiftLog: ShiftLog | null;
  readonly helpers: readonly RunSummary[];
  readonly checks: readonly GateCheck[];
  /** When the checks run and where they stand; null when the run names none or words the cadence itself. */
  readonly checking: RunChecking | null;
  readonly review: RunReview;
  /** The review record of each item that has a receipt: its comments, and whether it was accepted or sent back. */
  readonly reviews: readonly ItemReview[];
  /** The attempts of each item that asks for several: its lanes and every verdict. */
  readonly attempts: readonly ItemAttempts[];
  /** The changes of the shift that wait for the person's click. */
  readonly waitingChanges: readonly WaitingChange[];
}

export interface RunsResponse {
  readonly projectId: string;
  readonly runs: readonly RunSummary[];
}

export interface ReceiptDocument {
  readonly id: string;
  readonly itemId: string | null;
  readonly path: string;
  readonly kind: ReceiptKind;
  readonly markdown: string;
}

/** How a command ended, as far as its host said. `unknown` is a result that was not reported, never a pass. */
export const COMMAND_OUTCOMES = ["passed", "failed", "stopped", "unknown"] as const;
export type CommandOutcome = (typeof COMMAND_OUTCOMES)[number];

/** The characters of a command's output one request returns when it names no `limit`. */
export const COMMAND_OUTPUT_PORTION = 20000;

/** One time a command ran. */
export interface CommandAttempt {
  /** Epoch seconds. */
  readonly at: number;
  readonly outcome: CommandOutcome;
  /** The exit status, when the host gave one. */
  readonly exit: number | null;
  /** One line of what it said, with nothing secret in it. */
  readonly result: string;
  /** The host's id for the call, which asks for its output; empty when the host gave none. */
  readonly call: string;
  /** The tests a whole report named as failed; null when the output was no such report. */
  readonly failedTests: readonly string[] | null;
  /** How much it printed, in bytes. */
  readonly bytes: number;
}

/** Every attempt of one command in one place, in the order they ran. */
export interface CommandGroup {
  /** The command as it is safe to show. */
  readonly shown: string;
  /** Where it ran, below the work it belongs to; empty at its root. */
  readonly scope: string;
  readonly attempts: readonly CommandAttempt[];
}

/** A line of the receipt that says a command passed or failed when it was last observed otherwise. */
export interface CommandDiscrepancy {
  readonly shown: string;
  readonly claim: string;
  readonly observed: CommandOutcome;
}

export interface ReceiptCommands {
  readonly groups: readonly CommandGroup[];
  readonly discrepancies: readonly CommandDiscrepancy[];
}

/** A portion of a command's output, read from the session it ran in. */
export interface CommandOutput {
  /** False when the session's record is gone, was never on this computer, or keeps no result for the call. */
  readonly available: boolean;
  readonly text: string;
  /** Where this portion starts in the whole output, in characters. */
  readonly offset: number;
  readonly total: number;
  /** Whether the host cut the output short before it kept it. */
  readonly cutByHost: boolean;
}

/** What a run changed on its branch, from where it started. */
export interface RunDiff {
  readonly branch: string;
  readonly base: string;
  /** `git diff --stat`. */
  readonly stat: string;
  /** The whole patch. */
  readonly patch: string;
}

/** Why a run has no diff to show. */
export const DIFF_PROBLEMS = {
  /** The run's records name no branch, so there is nothing to compare. */
  noBranch: "no-branch",
  /** Git could not read the branch in the folder; Git's own report is in the log. */
  unreadable: "unreadable",
} as const;

export type DiffProblem = (typeof DIFF_PROBLEMS)[keyof typeof DIFF_PROBLEMS];

export interface RunDiffResponse {
  readonly diff: RunDiff | null;
  /** Why there is no diff, with the branch and the folder Git was asked about when it could not read them. */
  readonly problem: { readonly kind: DiffProblem; readonly branch: string | null; readonly folder: string | null } | null;
}

export interface RunActionReceipt {
  readonly outcome: RunOutcome;
  readonly runId: string;
  /** On a shift that started and whose watchman did not arm, so nothing revives its worker if it dies: why. */
  readonly unwatched?: { readonly reason: string };
  /** With `waiting`: the change the person is asked about. */
  readonly change?: WaitingChange;
}

/** How much later a shift ends: whole hours added to its deadline, or the moment itself. */
export type ExtendRequest = { hours: number } | { until: string };

/** One rule of rules.json by its dotted name: its new value, or `unset` to take its value out. */
export type RuleChangeRequest = { rule: string; scope: "shift" | "project" } & (
  | { value: unknown }
  | { unset: true }
);

/** What arming a shift's watchman takes: the connection a revived worker runs on, when it is not the one the shift was started on. */
export interface WatchmanRequest {
  readonly connection?: string;
}

/** How an item's several attempts are started. */
export const ATTEMPT_PACES = { together: "together", groups: "groups", sequential: "sequential" } as const;
export type AttemptPace = (typeof ATTEMPT_PACES)[keyof typeof ATTEMPT_PACES];

/** How one lane stands: not started yet, working, ended, or stopped before it ended. */
export const LANE_STATES = { waiting: "waiting", running: "running", ended: "ended", stopped: "stopped" } as const;
export type LaneState = (typeof LANE_STATES)[keyof typeof LANE_STATES];

/** Whether a verdict stands, or is a judge's word before the one who decides has chosen. */
export const VERDICT_STANDINGS = { recommended: "recommended", chosen: "chosen" } as const;
export type VerdictStanding = (typeof VERDICT_STANDINGS)[keyof typeof VERDICT_STANDINGS];

/** One lane of an item's attempts, or one of the models that judge them. */
export interface AttemptLane {
  /** The lane's number, from 1. */
  readonly number: number;
  /** Who works it, as a worker line writes a seat; empty for the item's own worker before it starts. */
  readonly seat: string;
  readonly state: LaneState;
  /** The name of the lane's own run, once it has one. */
  readonly run: string | null;
  readonly branch: string;
  /** The commits on its branch; empty when they cannot be counted. */
  readonly commits: string;
  /** The attempt's own account, relative to the project, when it wrote one. */
  readonly account: string | null;
}

/** One verdict on an item's attempts: the attempt taken, the attempts whose parts go with it, who gave it and why. */
export interface AttemptVerdict {
  readonly take: number;
  readonly with: readonly number[];
  readonly by: string;
  readonly standing: VerdictStanding;
  readonly at: string;
  readonly why: string;
}

/** An item's several attempts: what it asks for, how each lane stands, and every verdict in the order given. */
export interface ItemAttempts {
  readonly itemId: string;
  readonly count: number;
  readonly pace: AttemptPace;
  /** The pace as the item's own line writes it, such as `in groups of 2`. */
  readonly paceWords: string;
  readonly judge: { readonly person: boolean; readonly coordinator: boolean; readonly models: readonly string[] };
  readonly lanes: readonly AttemptLane[];
  readonly judges: readonly AttemptLane[];
  readonly verdicts: readonly AttemptVerdict[];
}

/** The person's choice among an item's attempts. */
export interface AttemptChoice {
  readonly take: number;
  /** The other attempts whose parts are combined into the one taken. */
  readonly with?: readonly number[];
  readonly why: string;
}

export interface AttemptChoiceResponse {
  readonly attempts: ItemAttempts | null;
}
