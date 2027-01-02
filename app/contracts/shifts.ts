import type { Seat } from "./agents.js";
import type { HealthWords, WorktreeLoss, WorktreeStays } from "./health.js";
import type { Agreement, BudgetLimits, HeldProfile, ItemEvidence, ItemField, PlanCompetition, PlanEdit, PlanItemRef, PlanRoles, PlanSection, PlanTeam, ReviewLimits, ShiftChecks, UnreadWords } from "./plans.js";
import type { ItemClosing, ItemState } from "./punch-list.js";
import { ITEM_CLOSINGS } from "./punch-list.js";
import type { Ballot, Decider, LeaveReason, Outcome, Revisions, Strategy } from "./timeline.js";

export { ITEM_CLOSINGS, ITEM_STATES, type ItemClosing, type ItemState } from "./punch-list.js";

/** Paths the shifts area serves. A `:shiftId` names a shift, or one of its agents, whose records read the same way. The UI and the server read them from here only. */
export const SHIFT_PATHS = {
  shifts: "/api/projects/:projectId/shifts",
  /** GET `?name=`: a `BranchNameResponse`, whether a shift can start on that branch. */
  branchName: "/api/projects/:projectId/branch-name",
  shift: "/api/projects/:projectId/shifts/:shiftId",
  receipt: "/api/projects/:projectId/shifts/:shiftId/receipts/:receiptId",
  /** The commands observed for the item a receipt belongs to. */
  receiptCommands: "/api/projects/:projectId/shifts/:shiftId/receipts/:receiptId/commands",
  /** One review action on the receipt's item: a comment, an acceptance, or sending it back. */
  receiptReview: "/api/projects/:projectId/shifts/:shiftId/receipts/:receiptId/review",
  /** POST a `CandidateChoice`: the person's choice among the candidates of one item's competition. */
  itemCompetition: "/api/projects/:projectId/shifts/:shiftId/items/:itemId/competition",
  /** A portion of what one of the shift's commands printed; `offset` and `limit` count characters. */
  commandOutput: "/api/projects/:projectId/shifts/:shiftId/commands/:callId/output",
  /** POST a `StopRequest`: stop a shift, or one of its agents. */
  stop: "/api/projects/:projectId/shifts/:shiftId/stop",
  /** POST a `ResumeRequest`: go on with a paused shift in place. */
  resume: "/api/projects/:projectId/shifts/:shiftId/resume",
  /** POST an `ArchiveRequest`: archive a finished or paused shift whole, with what was chosen about each item and decision it leaves open. The answer's `shiftId` is the one it has in the Archive. */
  file: "/api/projects/:projectId/shifts/:shiftId/file",
  /** GET a `ShiftContract`: the contract and the gates of a shift, with every change of them. */
  contract: "/api/projects/:projectId/shifts/:shiftId/contract",
  /** GET an `ItemChanges`: every change of one item since the shift began. */
  itemChanges: "/api/projects/:projectId/shifts/:shiftId/items/:itemId/changes",
  /** GET a `PlanAgentsResponse`: who each agent the shift's list names works as, and what stands in its way. */
  agents: "/api/projects/:projectId/shifts/:shiftId/agents",
  /** GET a `WorktreeChecks`: what only the shift's own worktrees hold, asked before it is archived. */
  worktreeChecks: "/api/projects/:projectId/shifts/:shiftId/worktree-checks",
  /** POST `{ takeBack?: boolean }`: mark an open item of a paused shift, or of a shift that never armed, as already done by the owner, or take that mark back. The person's own click (`PERSON_CLICK_HEADER`) is required. */
  itemAlreadyDone: "/api/projects/:projectId/shifts/:shiftId/items/:itemId/already-done",
  /** GET a `ShiftDeletePreview`: what deleting a paused shift, a finished shift, or a shift that never armed would take, and what would stay. */
  deletePreview: "/api/projects/:projectId/shifts/:shiftId/delete-preview",
  /** POST a `DeleteShiftRequest`: delete a paused shift, a finished shift, or a shift that never armed, after its name is typed. The person's own click (`PERSON_CLICK_HEADER`) is required. */
  deleteShift: "/api/projects/:projectId/shifts/:shiftId/delete",
  /** POST an `ExtendRequest`: move a running shift's deadline later. The person's own click (`PERSON_CLICK_HEADER`) does it at once; any other call is answered `waiting`, and the person accepts it at `waitingChange`. */
  extend: "/api/projects/:projectId/shifts/:shiftId/extend",
  /** POST a `RuleChangeRequest`: set one rule for the shift or for its project; a click and any other call are told apart as for `extend`. */
  rule: "/api/projects/:projectId/shifts/:shiftId/rule",
  /** POST a `WaitingChangeAnswer`: the person's own click accepts or declines a change an agent asked for. */
  waitingChange: "/api/projects/:projectId/shifts/:shiftId/changes/:changeId",
  /** POST a `WatchmanRequest`: arm the watchman of a running shift that has none. */
  watchman: "/api/projects/:projectId/shifts/:shiftId/watchman",
  /** POST a `ShiftEdit`: one change of the items, the contract, the gates or the agents of a shift that runs or is paused. The answer is the shift as its page reads it. */
  shiftEdit: "/api/projects/:projectId/shifts/:shiftId/items",
  /** POST a `ShiftItemToPlan`: move one item of a running or paused shift to a draft, a waiting plan, or a new plan. The answer is the shift as its page reads it. */
  shiftItemToPlan: "/api/projects/:projectId/shifts/:shiftId/items/to-plan",
  message: "/api/projects/:projectId/shifts/:shiftId/messages",
  diff: "/api/projects/:projectId/shifts/:shiftId/diff",
  image: "/api/projects/:projectId/shifts/:shiftId/images/*",
  /** A Markdown record of the project as the file it is, by its path inside the records folder. */
  recordFile: "/api/projects/:projectId/record-files/*",
} as const;

/** The images a shift serves from its receipts folder, by file extension. Beside them only its recordings are served as a file. */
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

/** The recordings a shift serves from its receipts folder, by file extension, at the images' address. */
export const RECEIPT_CLIP_TYPES = {
  mp4: "video/mp4",
  webm: "video/webm",
  mov: "video/quicktime",
  m4v: "video/x-m4v",
} as const;

/** The longest part of a recording one answer carries; a player asks for the next one. */
export const RECEIPT_CLIP_PART_BYTES = 4 * 1024 * 1024;

export const SHIFT_PLACES = {
  live: "live",
  filed: "filed",
} as const;

export type ShiftPlace = (typeof SHIFT_PLACES)[keyof typeof SHIFT_PLACES];

/** What an agent does in a shift, whatever model or character it is. */
export const AGENT_ROLES = {
  /** Directs the shift. The shift's own records are the Coordinator's. */
  coordinator: "coordinator",
  /** Produces an item, or one candidate of its competition. */
  builder: "builder",
  /** Examines an item's work before it is integrated. */
  reviewer: "reviewer",
  /** Evaluates the candidates of an item's competition. */
  judge: "judge",
} as const;

export type AgentRole = (typeof AGENT_ROLES)[keyof typeof AGENT_ROLES];

/** The same states `ns status` reports for a shift, plus a filed shift that has left the live folder. */
export const SHIFT_STATES = {
  armed: "armed",
  stopped: "stopped",
  ended: "ended",
  notArmed: "not-armed",
} as const;

export type ShiftState = (typeof SHIFT_STATES)[keyof typeof SHIFT_STATES];

/** What a file in a shift's receipts folder is: an item's receipt, the shift's morning page, or another page the shift keeps there. */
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

/** What a shift's summary says about an item or a decision. */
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

export const SHIFT_OUTCOMES = {
  started: "started",
  stopped: "stopped",
  sent: "sent",
  filed: "filed",
  /** A watchman watches the shift. */
  watched: "watched",
  changed: "changed",
  /** The change waits for the person's click; the answer carries it as `change`. */
  waiting: "waiting",
  declined: "declined",
  marked: "marked",
  takenBack: "taken-back",
  deleted: "deleted",
} as const;

export type ShiftOutcome = (typeof SHIFT_OUTCOMES)[keyof typeof SHIFT_OUTCOMES];

/** Codes for an action on a shift that did not change the records. */
export const SHIFT_ERROR_CODES = {
  invalidAction: "invalid-shift-action",
  pluginMissing: "plugin-missing",
  actionFailed: "shift-action-failed",
  /** Archiving moved nothing: another program has a file of the shift open. The detail is its name, when the system tells. */
  fileOpen: "shift-file-open",
  /** Archiving moved nothing: a program that was to be shut down first still runs. The detail is its name. */
  programStays: "shift-program-stays",
  /** The agent works only in folders the person trusts, and nobody trusted this one yet; a start with `trustFolder` says they do. */
  folderUntrusted: "folder-untrusted",
  /** Only the person's own click does this. */
  notByPerson: "not-by-person",
  /** The branch a start names cannot be used; nothing started, and the answer says what is wrong with it. */
  invalidBranch: "invalid-branch",
} as const;

/** What can be wrong with a branch name a start gives. */
export const BRANCH_PROBLEMS = {
  spaces: "spaces",
  /** A character Git keeps for itself: `~ ^ : ? * [ \` or a control character. */
  characters: "characters",
  /** It starts with a dash. */
  dash: "dash",
  /** It starts or ends with a slash, or has two in a row. */
  slashes: "slashes",
  /** It ends with a dot, has two in a row, or a part of it starts with one. */
  dots: "dots",
  /** A part of it ends with `.lock`. */
  lock: "lock",
  /** Git uses the word itself: `HEAD`, `@`, or a name with `@{`. */
  reserved: "reserved",
  long: "long",
  /** A branch whose name opens or continues this one is there, and Git cannot keep both. */
  clash: "clash",
  /** The branch is checked out in another folder. */
  held: "held",
  /** Git refuses it for a reason of its own. */
  refused: "refused",
} as const;
export type BranchProblem = (typeof BRANCH_PROBLEMS)[keyof typeof BRANCH_PROBLEMS];

/** The answer about a branch name: what is wrong with it, or null when a shift can start on it. */
export interface BranchNameResponse {
  readonly problem: { readonly kind: BranchProblem; /** The same in an English sentence, as agents and the terminal read it. */ readonly said: string } | null;
}

/**
 * A request to start a waiting plan, POSTed to the project's shifts. The branch is a name to use as
 * written, or the agent's choice: `branch` left out or empty. Only with the agent's choice may
 * `branchInstruction` say, in plain words, how the Coordinator should name it.
 * `profile` left out starts the plan as it stands. `null` is no profile: no profile is laid over the
 * shift, and what the owner set on this plan itself stays in force. A key copies that profile into
 * the plan, then starts.
 */
export interface StartShiftRequest {
  readonly plan: string;
  readonly host: string;
  readonly connection?: string;
  readonly background?: boolean;
  readonly model?: string;
  readonly effort?: string;
  readonly settings?: string;
  readonly branch?: string;
  readonly branchInstruction?: string;
  readonly trustFolder?: boolean;
  readonly profile?: string | null;
}

/** Who gave a shift's branch its name: the person, the Coordinator, or nobody yet, so it has the shift's own default name. */
export const BRANCH_NAMED_BY = { person: "person", coordinator: "coordinator", default: "default" } as const;
export type BranchNamedBy = (typeof BRANCH_NAMED_BY)[keyof typeof BRANCH_NAMED_BY];

/** The branch a shift works on. */
export interface ShiftBranch {
  readonly name: string;
  readonly namedBy: BranchNamedBy;
  /** What the person said about naming it; null when they said nothing. */
  readonly instruction: string | null;
}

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

export interface ShiftModel {
  readonly host: string;
  /** The connection of the host it ran on; null when the records name none, which is the host's default one. */
  readonly connection: string | null;
  readonly model: string;
}

/** Who ran a model on a shift: the run itself, a subagent of its conversations, or an agent noticed beside it. */
export const MODEL_RUNS = { own: "own", subagent: "subagent", helper: "helper" } as const;

/** What one model did on a shift, or for one of its agents. */
export interface ModelWork {
  readonly ran: (typeof MODEL_RUNS)[keyof typeof MODEL_RUNS];
  readonly host: string;
  /** The connection of the host; null for its default one, and when it ran on several. */
  readonly connection: string | null;
  /** Null when the records name none. */
  readonly model: string | null;
  /** How many agents it was; the run itself is one. */
  readonly agents: number;
  /** The seconds they worked, added up; 0 when nothing told. */
  readonly seconds: number;
  /** What they read and wrote. A subagent's stands with the conversation it worked in, so its own is empty. */
  readonly tokens: TokenCount;
  /** Tokens of agents whose program told only how many they were in all. */
  readonly unsplitTokens: number;
  /** How many of the agents told no tokens. */
  readonly untold: number;
  /** How many of the agents have no time on record. */
  readonly untimed: number;
}

/** Working and paused seconds summed from the receipt session lines. */
export interface ShiftTime {
  readonly workingSeconds: number;
  readonly pausedSeconds: number;
}

/** The sections an item can have: what to build, one its template adds, how it is checked, what shows it, how it is committed, and where it is worked. */
export const ITEM_SECTIONS = { what: "what", own: "own", verify: "verify", evidence: "evidence", commit: "commit", setup: "setup" } as const;
export type ItemSectionPart = (typeof ITEM_SECTIONS)[keyof typeof ITEM_SECTIONS];

/** What an item has beside its sections: its own line, its numbered criteria, and the lines that say who works it. */
export const ITEM_OWN_PARTS = { title: "title", done: "done", who: "who" } as const;
export type ItemOwnPart = (typeof ITEM_OWN_PARTS)[keyof typeof ITEM_OWN_PARTS];

export interface ItemSection {
  readonly part: ItemSectionPart;
  /** The name the item's template gives a section it adds; null for every other one. */
  readonly name: string | null;
  /** What it says, as Markdown. */
  readonly text: string;
}

export interface ShiftItem {
  readonly number: number;
  readonly id: string;
  readonly title: string;
  readonly state: ItemState;
  /** How it was closed without being worked; null for one that was not. */
  readonly closing: ItemClosing | null;
  /** The owner marked it already done on a paused shift, so the mark can be taken back until the shift is archived. */
  readonly ownerMarked: boolean;
  readonly receiptId: string | null;
  /** Its own file, relative to the project; left out in a list that is one file. */
  readonly path?: string;
  /** Its definition of done as numbered criteria, in order; empty for an item written as prose. */
  readonly criteria: readonly string[];
  /** What the list says under its line, by its sections, without its numbered criteria and who works it. Only when it says something. */
  readonly sections?: readonly ItemSection[];
  /** Who the list says builds it; null when it leaves that to the Coordinator. */
  readonly builder: Seat | null;
  /** What to build; null when the item has none. Left out by a core that does not send it yet. */
  readonly what?: string | null;
  readonly verify?: string | null;
  readonly evidence?: string | null;
  readonly shows?: ItemEvidence | null;
  readonly commit?: string | null;
  readonly touches?: string | null;
  readonly budget?: string | null;
  readonly limits?: BudgetLimits | { readonly unread: UnreadWords } | null;
  readonly receipt?: string | null;
  /** What the item is at; a change names the one it was read at. */
  readonly revision?: string;
  readonly priority?: string | null;
  /** True when the item was added after the shift started. */
  readonly addedLater?: boolean;
  /** True when the item was on the list at the start and was changed after it. */
  readonly changedLater?: boolean;
  /** How many changes of it since the shift began can be read at `itemChanges`. Left out for an item that has none, and by a core that does not send it yet. */
  readonly changes?: number;
  /** When the item was created, ISO in UTC. */
  readonly created?: string;
  /** When the item was last modified, ISO in UTC. */
  readonly modified?: string;
  /** Who last modified the item. */
  readonly modifiedBy?: string;
}

/** Who an item's own lines plan to work on it. */
export interface PlannedItem extends PlanRoles {
  /** Null for an item with no id yet. */
  readonly id: string | null;
  readonly competition: PlanCompetition | null;
}

/** Who a shift's list plans to work: its Coordinator and Builders, the roles it gives every item, and those each item names itself. A core from before a shift's agents could be changed leaves out what its Coordinator does and who commits. */
export interface PlannedWork extends Pick<PlanTeam, "coordinator" | "builders">, Partial<Pick<PlanTeam, "onlyDirects" | "commits">> {
  readonly roles: PlanRoles;
  readonly items: readonly PlannedItem[];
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
  /** The computer it was written on; empty when it had no name. */
  readonly computer: string;
  readonly at: string;
  /** What it is about: the receipt's section, and the line in it when one was picked. */
  readonly on: string;
  readonly text: string;
  /** Whether it still waits for the agent: a question or a request with no reply. */
  readonly open: boolean;
  readonly replies: readonly CommentReply[];
}

export type ReviewVerdict =
  | { readonly verdict: "accepted"; readonly by: string; readonly computer: string; readonly at: string }
  | {
      readonly verdict: "sent-back";
      readonly by: string;
      readonly computer: string;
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

/** What a review by another agent came to. */
export const AGENT_VERDICTS = { approved: "approved", changesRequested: "changes-requested" } as const;
export type AgentVerdict = (typeof AGENT_VERDICTS)[keyof typeof AGENT_VERDICTS];

/** One finding of a Reviewer, and what became of it. */
export interface AgentFinding {
  readonly number: number;
  readonly serious: boolean;
  readonly text: string;
  /** Whether it is closed: fixed and read again, let stand, or ticked by hand. */
  readonly settled: boolean;
  /** The review that read the fix; null when no review did. */
  readonly fixedIn: number | null;
  /** Why the Coordinator let it stand; null when it did not. */
  readonly setAside: string | null;
}

/** One review another agent made of an item's work. */
export interface AgentReview {
  readonly itemId: string;
  readonly number: number;
  /** Its page, relative to the project. */
  readonly path: string;
  /** Who reviews, as the page names it. */
  readonly reviewer: string;
  /** The round it belongs to, in which every Reviewer of the item reads the same work, from 1. */
  readonly round: number;
  /** Which of the item's Reviewers gives it, from 1. */
  readonly turn: number;
  /** Null while the review goes on. */
  readonly verdict: AgentVerdict | null;
  /** When the verdict was given, as the page writes it; empty before. */
  readonly at: string;
  readonly findings: readonly AgentFinding[];
  /** The lines among the findings that cannot be read as one. */
  readonly unread: readonly string[];
}

/** One round of an item that several Reviewers read, each named by its number. */
export interface ReviewRound {
  readonly number: number;
  readonly approved: readonly number[];
  readonly returned: readonly number[];
  /** Those who gave no verdict in it. */
  readonly missing: readonly number[];
  /** Whether their vote took the work; null while it is not complete, and where they do not vote. */
  readonly passed: boolean | null;
}

/** The rounds of review an item had, the first one first, and how its Reviewers came to their answer. */
export interface ItemReviewRounds {
  readonly itemId: string;
  readonly reviewers: number;
  /** Null when the plan's words name no way to agree. */
  readonly agreement: Agreement | null;
  /** The most rounds the plan allows; null when it sets none. */
  readonly limits: ReviewLimits | null;
  readonly rounds: readonly ReviewRound[];
}

/** One review action on a receipt's item. `by` names who acts; left out, the person's own name does. */
export type ReviewAction =
  | { readonly action: "comment"; readonly kind: CommentKind; readonly on: string; readonly text: string; readonly by?: string }
  | { readonly action: "accept"; readonly by?: string }
  | { readonly action: "send-back"; readonly reason: string; readonly to?: RevisionPlace; readonly plan?: string; readonly place?: number; readonly by?: string };

export interface ReviewResponse {
  readonly review: ItemReview | null;
  /** Why the review was not signed, when it still stands. */
  readonly warning?: string;
}

/** How a receipt answers one done criterion. `not-checked` is also what an answer with no proof counts as. */
export const CRITERION_ANSWERS = { met: "met", notMet: "not-met", notChecked: "not-checked" } as const;
export type CriterionAnswer = (typeof CRITERION_ANSWERS)[keyof typeof CRITERION_ANSWERS];

export interface ReceiptLink {
  readonly id: string;
  readonly itemId: string | null;
  readonly path: string;
  readonly kind: ReceiptKind;
  /** Who worked it, as the receipts index names them. Only when the file records someone. */
  readonly agent?: string;
  /** When its first session began, as an ISO time. Only when the file records a start. */
  readonly startedAt?: string;
  /** When its last session ended, as an ISO time. Only when the item is not at work and the file records an end. */
  readonly endedAt?: string;
  /** The seconds it was worked. Only when the file records working time. */
  readonly workingSeconds?: number;
  /** The item, as the list names it, that its work is counted with. Only when the records cannot tell the two apart. */
  readonly countedWith?: string;
  /** The tokens its file records. Only when usage was recorded. */
  readonly tokens?: TokenCount;
}

/** One recorded time a check ran. */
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

/** One line of a shift's summary, linked to the record it is about. */
export interface ShiftFinding {
  readonly kind: FindingKind;
  readonly itemId: string | null;
  readonly receiptId: string | null;
  readonly decisionId: string | null;
  readonly title: string;
  /** What the record says about it, as written; null when it says nothing more. */
  readonly note: string | null;
}

/** What finished, what failed, what waits for a decision and what no check covered, and the receipts to read first. */
export interface ShiftReview {
  readonly findings: readonly ShiftFinding[];
  /** Receipt ids, first to last. */
  readonly first: readonly string[];
  /** True when that order is the shift's own, from its morning page. */
  readonly recordedOrder: boolean;
}

export interface EvidenceLink {
  readonly id: string;
  readonly path: string;
  readonly kind: EvidenceKind;
}

export interface SnagEntry {
  /** The id of its file, or worked out from its words while it is a line of the log. */
  readonly id: string;
  /** The item it was found on, by id; null when it names none of the shift's items. */
  readonly itemId: string | null;
  readonly text: string;
  readonly title: string;
  /** What the log says after the title, as Markdown. */
  readonly evidence: string;
  /** How it was settled, as the log writes it; null while it is open. */
  readonly disposition: string | null;
  /** The day it was found, as `YYYY-MM-DD`; empty when the log gives none. */
  readonly day: string;
  /** The file that holds it, relative to the project: its own, or the log while it is still a line of it. */
  readonly path: string;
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

/** Who wrote a message in a shift's thread: the person through `ns send-message`, or the agent it was sent to. */
export const MESSAGE_SENDERS = { owner: "owner", agent: "agent" } as const;
export type MessageSender = (typeof MESSAGE_SENDERS)[keyof typeof MESSAGE_SENDERS];

export interface ShiftMessage {
  readonly from: MessageSender;
  /** The local time the heading records, as written. */
  readonly time: string;
  readonly text: string;
}

export interface MessageThread {
  readonly path: string;
  readonly messages: readonly ShiftMessage[];
}

export interface ShiftLog {
  readonly path: string;
  readonly lines: readonly string[];
}

/** Stops a shift or an agent. A command that runs finishes first, unless `now` cuts it off. */
export interface StopRequest {
  /** Why, in one line. */
  readonly reason?: string;
  /** Ends the agents Nightshift started at once, whatever they run. */
  readonly now?: boolean;
}

/** One that still works on a shift that was told to stop. */
export interface StillAtWork {
  /** The agent, by its id; null for the Coordinator. */
  readonly agentId: string | null;
  /** The host of a conversation a person opened, which only they can interrupt; null for an agent Nightshift started. */
  readonly conversation: string | null;
  /** The command it waits for, without secrets; null while it runs none. */
  readonly command: string | null;
  /** When that command began, as an ISO time. */
  readonly since: string | null;
}

/** A shift, or one of its agents: each agent keeps records of its own, which read the same way. */
export interface ShiftSummary {
  readonly id: string;
  readonly place: ShiftPlace;
  /** The archive folder a filed shift is in, as the project's layout named it; null for a live one. */
  readonly archive: string | null;
  /** The day it was archived, as YYYY-MM-DD; null for a live shift, and when its records do not say. */
  readonly filedOn: string | null;
  /** The day a filed shift is ordered by among others: the day it was archived, else the nearest its records give. Never shown as the day it was archived. Only there for a filed shift with such a day. */
  readonly orderedOn?: string;
  /** What the agent does there; a shift's own is the Coordinator. */
  readonly role: AgentRole;
  /** The number of the candidate a Builder makes, or of a Judge, from 1; null for everyone else. */
  readonly number: number | null;
  /** The shift an agent belongs to; null for a shift. */
  readonly parentId: string | null;
  readonly itemId: string | null;
  readonly state: ShiftState;
  /** Why nobody works it although its state is armed: the agent that did is gone. Only then is it there; a shift's own is about its Coordinator. */
  readonly gone?: LeaveReason;
  /** When its work stopped, as an ISO time: only while it is armed and nobody works on it, as in a usage limit. */
  readonly idleSince?: string;
  /** Who still works on it although it was told to stop. Only there until the last of them has left; it can be resumed then. */
  readonly stopping?: readonly StillAtWork[];
  /** When it started, as an ISO time. Only on a shift that did, and whose records say when. */
  readonly startedAt?: string;
  /** When its Coordinator or one of its agents last worked on it, as an ISO time. Only on a shift somebody worked on, and whose records say when. */
  readonly lastActiveAt?: string;
  /** The seconds between both in which it was paused. Only there for a shift that was; null when its records do not say how long a pause lasted. */
  readonly stoodStillSeconds?: number | null;
  /** How many subagents work inside its sessions now that none of its records names, counted as its computer use counts them. Only there while there are some. */
  readonly subagents?: number;
  readonly title: string;
  readonly open: number;
  readonly ticked: number;
  readonly stopped: number;
  /** Its items closed without being worked, which none of the three before counts. */
  readonly closed: number;
  readonly openItemId: string | null;
  readonly tokens: TokenCount;
  readonly models: readonly ShiftModel[];
  /** What each model did, one entry for each model of a host and each way it ran; its agents have theirs. Left out by a core that does not send it yet. */
  readonly work?: readonly ModelWork[];
  readonly time: ShiftTime;
  /** Its items by title, in list order, so a list can be searched by them. */
  readonly itemTitles: readonly string[];
  /** The items of a finished shift whose evidence its owner asked for and is not there, as its list names them. Only there while some is missing. */
  readonly evidenceMissing?: readonly string[];
  /** The pause a live shift stands in; null while it works, once it is done, and for an agent. */
  readonly pause: ShiftPause | null;
  /** What it leaves open when it is archived, read the way archiving reads it; null for a shift that cannot be archived where it stands, and for one whose records cannot be read. */
  readonly leaves: ShiftLeaves | null;
  /** What of it waits for the person, its agents' decisions with its own. On a project's list of shifts and on the shift's page, on a shift that is not filed, and only while something waits. */
  readonly waits?: ShiftWaits;
}

/** How many decisions of a shift wait for an answer, and how many of its findings are open, counted as the project's own lists count them. */
export interface ShiftWaits {
  readonly decisions: number;
  readonly findings: number;
}

/** An open item or decision of a shift: the id a choice about it names, and its title. */
export interface LeftOpen {
  readonly id: string;
  readonly title: string;
}

/** The open work of a shift to archive: each unfinished item and open decision, which the person chooses about, and how many open findings go to the project's own. */
export interface ShiftLeaves {
  readonly items: readonly LeftOpen[];
  readonly decisions: readonly LeftOpen[];
  readonly findings: number;
}

/** What can become of an open item when its shift is archived: a draft of its own, or it is closed. */
export const ITEM_BECOMES = { drafts: "drafts", alreadyDone: ITEM_CLOSINGS.alreadyDone, notNeeded: ITEM_CLOSINGS.notNeeded } as const;
export type ItemBecomes = (typeof ITEM_BECOMES)[keyof typeof ITEM_BECOMES];

export interface ItemChoice {
  readonly id: string;
  readonly becomes: ItemBecomes;
}

/** What deleting a paused or finished shift would take, and what stays when a box is left unticked. */
export interface ShiftDeletePreview {
  readonly name: string;
  readonly title: string;
  /** Who still works on the shift; null when nobody does. */
  readonly atWork: string | null;
  readonly worktrees: readonly {
    readonly path: string;
    readonly branch: string;
    readonly uncommitted: readonly string[];
  }[];
  readonly branches: readonly {
    readonly name: string;
    readonly merged: boolean;
    readonly into: string | null;
    readonly commitsLost: number;
  }[];
  readonly stays: readonly {
    readonly kind: string;
    readonly path: string;
    readonly said: string;
  }[];
}

/** Deletes a shift. The name typed must be the shift's folder. Only a worktree, uncommitted work or branch named here goes. */
export interface DeleteShiftRequest {
  readonly name: string;
  readonly worktrees?: readonly string[];
  readonly uncommitted?: readonly string[];
  readonly branches?: readonly string[];
  /** The uncommitted files the window showed, for each worktree whose uncommitted work may go. */
  readonly shownUncommitted?: readonly {
    readonly path: string;
    readonly files: readonly string[];
  }[];
}

/** Archives a shift. It is refused, and nothing moves, while an open item or decision has no choice; a decision answered first needs none. */
export interface ArchiveRequest {
  readonly items?: readonly ItemChoice[];
  /** The decisions that stay open in the project, by id. */
  readonly keepDecisions?: readonly string[];
  /** What becomes of the shift's worktrees something was found in; one that is not named stays when it holds something. */
  readonly worktrees?: readonly WorktreeChoice[];
}

/** What the person chose about one worktree: it stays, or it goes once everything they agreed to is done. */
export interface WorktreeChoice {
  readonly path: string;
  readonly stays: boolean;
  /** The programs to shut down first, by the id of each. */
  readonly programs?: readonly string[];
  /** The commits on no branch that get a branch each. */
  readonly commits?: readonly string[];
  /** The approval of the files that may be deleted with it. */
  readonly approval?: string;
}

/** A commit that no branch holds. */
export interface StrayCommit {
  readonly commit: string;
  readonly short: string;
  readonly subject: string;
}

/** What only one of a shift's own worktrees holds. */
export interface WorktreeCheck {
  /** Its folder, as the running programs name it. */
  readonly path: string;
  readonly branch: string;
  /** Why it cannot go whatever is chosen; null when it can. */
  readonly stays: WorktreeStays | null;
  readonly commits: readonly StrayCommit[];
  /** The files that would be lost with it, not committed or ignored by Git; null when they cannot be named. */
  readonly loss: WorktreeLoss | null;
}

/** The shift's own worktrees before it is archived. */
export interface WorktreeChecks {
  /** The setting that lets worktrees go is on; when it is off, every folder stays. */
  readonly goes: boolean;
  readonly worktrees: readonly WorktreeCheck[];
}

export interface ShiftChecking {
  readonly checks: ShiftChecks;
  /** When one of them last ran, as an ISO time. */
  readonly lastRanAt: string | null;
  /** How many items were done since. */
  readonly itemsSince: number;
  readonly due: boolean;
}

/** Whether a running shift is brought back when its session stops: a watchman watches it, none does, or its rules turn the watchman off. */
export const SHIFT_WATCH = { watched: "watched", unwatched: "unwatched", off: "off" } as const;
export type ShiftWatch = (typeof SHIFT_WATCH)[keyof typeof SHIFT_WATCH];

/** The watchman of a running shift: the agent whose sessions it starts again, and how often it looks. */
export interface ShiftWatchman {
  readonly host: string;
  readonly everyMinutes: number;
}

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
  /** When the work went on after it; null while it has not. */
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
  /** How much of that it was paused; null also when its records do not say how long a pause lasted. */
  readonly pausedSeconds: number | null;
  readonly pauses: readonly ShiftPause[];
}

/** What a filed shift left open: an unanswered decision, an unfinished item, or an open snag. */
export const CARRIED_KINDS = { decision: "decision", item: "item", snag: "snag" } as const;
export type CarriedKind = (typeof CARRIED_KINDS)[keyof typeof CARRIED_KINDS];

/** A record a shift left open when it was filed, and where in the project it went. */
export interface CarriedRecord {
  readonly kind: CarriedKind;
  readonly title: string;
  /** How it stood when the shift was filed, as the reference in its place says. */
  readonly status: string;
  readonly filedOn: string;
  /** The item it was in the shift's list; null for a decision or a snag. */
  readonly itemId: string | null;
  /** The id of the draft, the decision or the snag it is now; null for a snag that is still a line of the project's log. */
  readonly recordId: string | null;
  /** The file it is in now, relative to the project. */
  readonly path: string;
}

export interface ShiftDetail extends ShiftSummary {
  /** The work a filed shift left open and where it went; none for a live shift. */
  readonly carried: readonly CarriedRecord[];
  /** Only on a shift: its agents share it. */
  readonly history?: ShiftHistory;
  /** How it is watched, as `ns status` and `ns doctor` say it; only on a shift that is running. */
  readonly watch?: ShiftWatch;
  /** Who watches it; only on a shift that is watched. */
  readonly watchman?: ShiftWatchman;
  /** Only on a shift that works on a branch of its own. */
  readonly branch?: ShiftBranch;
  /** Since when the watchman's session works it in the background, as an ISO time; left out when its conversation works it or nobody does. */
  readonly broughtBack?: string;
  /** True when its runtime state is damaged, so that only Reset takes it further. */
  readonly damaged?: true;
  /** When a running shift stops, as an ISO time; left out for one with no deadline, and for any other shift. */
  readonly deadline?: string;
  readonly items: readonly ShiftItem[];
  /** The parts of an item on lines of their own that the plan item template in use lists; the item form offers these. Left out by a core that does not send it yet. */
  readonly itemFields?: readonly ItemField[];
  /** How its contract and its gates changed; null for a shift that began before that was kept, and left out by a core that does not send it yet. */
  readonly contractChanges?: { readonly contract: ContractChanges; readonly gates: ContractChanges } | null;
  /** The file its contract is in, relative to the project, with the items too in a list that is one file; left out when it has none. */
  readonly punchList?: string;
  /** Who its list plans to work; left out when it has none. */
  readonly planned?: PlannedWork;
  readonly receipts: readonly ReceiptLink[];
  readonly evidence: readonly EvidenceLink[];
  readonly snags: SnagLog | null;
  readonly messages: MessageThread | null;
  readonly shiftLog: ShiftLog | null;
  /** The agents it started, besides the Coordinator. */
  readonly agents: readonly ShiftSummary[];
  readonly checks: readonly GateCheck[];
  /** When the checks run and where they stand; null when the shift words the cadence itself, or names no check though it asks for some. */
  readonly checking: ShiftChecking | null;
  readonly review: ShiftReview;
  /** The review record of each item that has a receipt: its comments, and whether it was accepted or sent back. */
  readonly reviews: readonly ItemReview[];
  /** The reviews other agents made, by item and then oldest first. */
  readonly agentReviews: readonly AgentReview[];
  /** The items several Reviewers read; left out where the shift's list is gone. */
  readonly reviewRounds?: readonly ItemReviewRounds[];
  /** The competition of each item that has one: its candidates, its Judges and every verdict. */
  readonly competitions: readonly ItemCompetition[];
  /** The changes of the shift that wait for the person's click. */
  readonly waitingChanges: readonly WaitingChange[];
  /** The profile it was made from, copied whole; null when it named none. Left out by a core that does not send it yet. */
  readonly profile?: HeldProfile | null;
}

export interface ShiftsResponse {
  readonly projectId: string;
  /** Every shift and every agent of one. */
  readonly shifts: readonly ShiftSummary[];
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

/** What a shift changed on its branch, from where it started. */
export interface ShiftDiff {
  readonly branch: string;
  readonly base: string;
  /** `git diff --stat`. */
  readonly stat: string;
  /** The whole patch. */
  readonly patch: string;
}

/** Why a shift has no diff to show. */
export const DIFF_PROBLEMS = {
  /** The shift's records name no branch, so there is nothing to compare. */
  noBranch: "no-branch",
  /** Git could not read the branch in the folder; Git's own report is in the log. */
  unreadable: "unreadable",
} as const;

export type DiffProblem = (typeof DIFF_PROBLEMS)[keyof typeof DIFF_PROBLEMS];

export interface ShiftDiffResponse {
  readonly diff: ShiftDiff | null;
  /** Why there is no diff, with the branch and the folder Git was asked about when it could not read them. */
  readonly problem: { readonly kind: DiffProblem; readonly branch: string | null; readonly folder: string | null } | null;
}

/** Why the watchman of a shift that started did not arm: in English, and what a page words it from. */
export interface NotArmed {
  readonly reason: string;
  readonly words: HealthWords;
}

export interface ShiftActionReceipt {
  readonly outcome: ShiftOutcome;
  readonly shiftId: string;
  /** On a shift that started and whose watchman did not arm, so nothing revives its agent if it dies: why. */
  readonly unwatched?: NotArmed;
  /** With `waiting`: the change the person is asked about. */
  readonly change?: WaitingChange;
  /** Why the start was not signed, when it still stands. */
  readonly warning?: string;
}

/** What resuming a shift may change; left out, the agent its list names goes on, else the one that worked it. */
export interface ResumeRequest {
  readonly host?: string;
  readonly connection?: string;
  readonly model?: string;
  readonly effort?: string;
  /** The person trusts the project's folder, after a resume answered `folder-untrusted`. */
  readonly trustFolder?: boolean;
}

/** How much later a shift ends: whole hours added to its deadline, or the moment itself. */
export type ExtendRequest = { hours: number } | { until: string };

/** One rule of rules.json by its dotted name: its new value, or `unset` to take its value out. */
export type RuleChangeRequest = { rule: string; scope: "shift" | "project" } & (
  | { value: unknown }
  | { unset: true }
);

/** What arming a shift's watchman takes: the connection a revived agent runs on, when it is not the one the shift was started on. */
export interface WatchmanRequest {
  readonly connection?: string;
}

/** How the Builders of a competition are started. */
export const COMPETITION_PACES = { together: "together", groups: "groups", sequential: "sequential" } as const;
export type CompetitionPace = (typeof COMPETITION_PACES)[keyof typeof COMPETITION_PACES];

/** How the agent of one candidate, or a Judge, stands: not started yet, working, ended, or stopped before it ended. */
export const CANDIDATE_STATES = { waiting: "waiting", running: "running", ended: "ended", stopped: "stopped" } as const;
export type CandidateState = (typeof CANDIDATE_STATES)[keyof typeof CANDIDATE_STATES];

/** Whether a verdict stands, or is a Judge's word before the one who decides has chosen. */
export const VERDICT_STANDINGS = { recommended: "recommended", chosen: "chosen" } as const;
export type VerdictStanding = (typeof VERDICT_STANDINGS)[keyof typeof VERDICT_STANDINGS];

/** The Builder of one candidate, or one Judge. */
export interface CompetitionAgent {
  /** The candidate's number, or the Judge's, from 1. */
  readonly number: number;
  /** Who it is, as the item's line writes a seat; empty for the item's own Builder before it starts. */
  readonly seat: string;
  readonly state: CandidateState;
  /** The name of its own records, once it has started. */
  readonly agent: string | null;
  readonly branch: string;
  /** The commits on its branch; empty when they cannot be counted. */
  readonly commits: string;
  /** The candidate's own account, relative to the project, when it wrote one. */
  readonly account: string | null;
}

/** One verdict on a competition: the candidate taken, the candidates whose parts go with it, who gave it and why. */
export interface CompetitionVerdict {
  readonly take: number;
  readonly with: readonly number[];
  readonly by: string;
  readonly standing: VerdictStanding;
  readonly at: string;
  readonly why: string;
}

/** A competition's vote, as its record holds it. */
export interface Judging {
  readonly strategy: Strategy;
  readonly judges: readonly { readonly number: number; readonly seat: string }[];
  /** Whether the person has the last word. */
  readonly ownerDecides: boolean;
  /** The candidates put to the vote, each at the revisions to be read. */
  readonly candidates: readonly { readonly number: number; readonly revisions: Revisions }[];
  readonly ballots: readonly Ballot[];
  /** The Judges asked about the candidates as they stand now. */
  readonly asked: readonly number[];
  /** What the ballots recorded so far come to. */
  readonly outcome: Outcome;
  readonly settled: { readonly by: Decider; readonly candidate: number | null; readonly with: readonly number[] } | null;
}

/** An item's competition: what it asks for, how each candidate stands, and every verdict in the order given. */
export interface ItemCompetition {
  readonly itemId: string;
  readonly count: number;
  readonly pace: CompetitionPace;
  /** The pace as the item's own line writes it, such as `in groups of 2`. */
  readonly paceWords: string;
  readonly judge: { readonly person: boolean; readonly coordinator: boolean; readonly models: readonly string[] };
  /** How the Judges' ballots are counted; null when the item's line names none that can be read. */
  readonly strategy: Strategy | null;
  /** The vote so far; null while no Judge was asked. */
  readonly judging: Judging | null;
  readonly candidates: readonly CompetitionAgent[];
  readonly judges: readonly CompetitionAgent[];
  readonly verdicts: readonly CompetitionVerdict[];
}

/** The person's choice among the candidates of a competition. */
export interface CandidateChoice {
  readonly take: number;
  /** The other candidates whose parts are combined into the one taken. */
  readonly with?: readonly number[];
  readonly why: string;
}

export interface CandidateChoiceResponse {
  readonly competition: ItemCompetition | null;
}

/** Who the history names for a change made straight in the file. */
export const CHANGED_BY_HAND = "hand";

/** One change of a shift's contract, or of its gates. */
export interface ContractChange {
  /** Who made it, or `CHANGED_BY_HAND`. */
  readonly by: string;
  /** When, as an ISO time. */
  readonly at: string;
  /** The whole text before it, and after it. */
  readonly before: string;
  readonly after: string;
}

/** The contract and the gates of a shift, as they are now and as they changed. */
export interface ShiftContract {
  /** The file the contract is in, relative to the project. */
  readonly path: string;
  readonly opening: PlanSection;
  readonly sections: readonly PlanSection[];
  readonly gates: PlanSection;
  /** The changes of each, the newest first; null for a shift that began before they were kept. */
  readonly history: { readonly contract: readonly ContractChange[]; readonly gates: readonly ContractChange[] } | null;
}

/** A part of an item that one change wrote, took out or added. */
export interface ChangedItemPart {
  readonly part: ItemSectionPart | ItemOwnPart;
  /** The name the item's template gives a section it adds; null for every other part. */
  readonly name: string | null;
  /** Empty for a part that was added. */
  readonly before: string;
  /** Empty for a part that was taken out. */
  readonly after: string;
}

/** One change of an item, or what changed in it over steps that were not kept. */
export interface ItemChange {
  /** Who made it, or `CHANGED_BY_HAND`; null when the steps between the two texts were not kept. */
  readonly by: string | null;
  /** When, as an ISO time; null when the steps were not kept. */
  readonly at: string | null;
  /** Its place in the list before and after, from 1; null for a change that moved it nowhere. */
  readonly places: { readonly from: number; readonly to: number } | null;
  /** Whether the item says the same before and after. */
  readonly isSameText: boolean;
  /** The parts it changed; none when it only moved the item, or only put its lines in another order. */
  readonly parts: readonly ChangedItemPart[];
}

/** Every change of an item since the shift began, the newest first. */
export interface ItemChanges {
  readonly changes: readonly ItemChange[];
}

/** How often the contract or the gates changed since the shift began, and the last change. */
export interface ContractChanges {
  readonly count: number;
  readonly last: { readonly by: string; readonly at: string } | null;
}

/** One edit of the items, the contract, the gates or the agents of a shift that runs or is paused. `takeOff` takes the agent working the item off before a move or a deletion. */
export type ShiftEdit = Extract<PlanEdit, { op: "add" | "change" | "move" | "remove" | "opening" | "section" | "move-section" | "remove-section" | "gates" | "agent" | "at-once" | "commits" | "roles" | "team" }> & {
  readonly takeOff?: boolean;
};

/** Move one item of a running or paused shift to a draft, a waiting plan, or a new plan. */
export interface ShiftItemToPlan {
  readonly item: PlanItemRef;
  readonly to?: string;
  readonly draft?: boolean;
  readonly newPlan?: string;
  readonly takeOff?: boolean;
}
