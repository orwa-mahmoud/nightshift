import type { ItemState } from "./punch-list.js";

export { ITEM_STATES, type ItemState } from "./punch-list.js";

/** Paths the runs area serves. The UI and the server read them from here only. */
export const RUN_PATHS = {
  runs: "/api/projects/:projectId/runs",
  run: "/api/projects/:projectId/runs/:runId",
  receipt: "/api/projects/:projectId/runs/:runId/receipts/:receiptId",
  stop: "/api/projects/:projectId/runs/:runId/stop",
  message: "/api/projects/:projectId/runs/:runId/messages",
  diff: "/api/projects/:projectId/runs/:runId/diff",
  image: "/api/projects/:projectId/runs/:runId/images/*",
  /** A Markdown record of the project as the file it is, by its path inside the records folder. */
  recordFile: "/api/projects/:projectId/record-files/*",
} as const;

/** The run folder that holds receipts and the images they show. */
export const RECEIPTS_FOLDER = "receipts";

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

/** The type a receipts-relative image path is served as; undefined for a path with parent steps or an unknown extension. */
export const receiptImageType = (path: string): string | undefined => {
  if (path === "" || path.includes("\\") || path.includes("\0") || path.startsWith("/")) return undefined;
  if (path.split("/").some((part) => part === "" || part === "." || part === "..")) return undefined;
  const extension = path.slice(path.lastIndexOf(".") + 1).toLowerCase();
  return Object.hasOwn(RECEIPT_IMAGE_TYPES, extension) ? RECEIPT_IMAGE_TYPES[extension as keyof typeof RECEIPT_IMAGE_TYPES] : undefined;
};

export const RUN_PLACES = {
  live: "live",
  filed: "filed",
} as const;

export type RunPlace = (typeof RUN_PLACES)[keyof typeof RUN_PLACES];

export const RUN_ROLES = {
  shift: "shift",
  helper: "helper",
  review: "review",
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
} as const;

export type RunOutcome = (typeof RUN_OUTCOMES)[keyof typeof RUN_OUTCOMES];

/** Codes for a run action that did not change the records. */
export const RUN_ERROR_CODES = {
  invalidAction: "invalid-run-action",
  pluginMissing: "plugin-missing",
  actionFailed: "run-action-failed",
} as const;

export type RunErrorCode = (typeof RUN_ERROR_CODES)[keyof typeof RUN_ERROR_CODES];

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
}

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

export interface RunDetail extends RunSummary {
  readonly items: readonly RunItem[];
  readonly receipts: readonly ReceiptLink[];
  readonly evidence: readonly EvidenceLink[];
  readonly snags: SnagLog | null;
  readonly messages: MessageThread | null;
  readonly shiftLog: ShiftLog | null;
  readonly helpers: readonly RunSummary[];
  readonly checks: readonly GateCheck[];
  readonly review: RunReview;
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

/** What a run changed on its branch, from where it started. */
export interface RunDiff {
  readonly branch: string;
  readonly base: string;
  /** `git diff --stat`. */
  readonly stat: string;
  readonly patch: string;
  /** True when the patch was longer than the app shows and was cut. */
  readonly truncated: boolean;
}

export interface RunDiffResponse {
  readonly diff: RunDiff | null;
  /** Why there is no diff: the run records no branch, or Git could not read it. */
  readonly problem: string | null;
}

export interface RunActionReceipt {
  readonly outcome: RunOutcome;
  readonly runId: string;
}
