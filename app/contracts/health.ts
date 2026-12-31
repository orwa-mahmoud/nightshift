import type { ComparedLine } from "./templates.js";

/**
 * The health of the projects: what `ns doctor` finds in each, read-only, and the repairs an `ns`
 * command makes. The app runs a repair only when the project's own findings name it.
 */

export const HEALTH_PATHS = {
  /** GET: every listed project's findings. */
  all: "/api/health",
  /** GET: one project's findings. */
  project: "/api/projects/:projectId/health",
  /** POST a `RepairRequest`: run the fix one of the project's findings names. */
  repairs: "/api/projects/:projectId/repairs",
  /** POST a `ProblemReportRequest`: the filled bug form. It writes nothing and sends nothing. */
  problemReports: "/api/projects/:projectId/problem-reports",
  /** GET the worktrees the project's shifts left; POST a `WorktreeRemovalRequest` to remove one. */
  worktrees: "/api/projects/:projectId/worktrees-left",
  /** GET a `RunningResponse`: what runs from the worktrees of the project's shifts. POST a `ProgramStop`: shut one program down. */
  running: "/api/projects/:projectId/running",
  /** POST: save a support file in the project; answers a `SupportFile`. It is sent nowhere. */
  support: "/api/projects/:projectId/support-file",
  /** GET: what Cleaner would take, `?shift=` for one shift; POST a `CleanRequest`: take it. */
  clean: "/api/projects/:projectId/maintenance/clean",
  /** GET: every Cleaner pass the project's shifts recorded, newest first. */
  cleanHistory: "/api/projects/:projectId/maintenance/history",
  /** GET: what `ns retain-history` would expire, keep and protect; `?condensed` the filed shifts the condensed history stands for, `?logs` their runtime logs, `?shift` one archive folder; POST a `RetentionApplyRequest`: remove the approved candidates. */
  retention: "/api/projects/:projectId/maintenance/retention",
  /** POST a `RetentionExportRequest`: write candidates to a verified compressed archive; removes nothing. */
  retentionExport: "/api/projects/:projectId/maintenance/retention/export",
  /** POST a `RetentionRestoreRequest`: put an exported archive back, verified against its manifest. */
  retentionRestore: "/api/projects/:projectId/maintenance/retention/restore",
  /** GET: how much room the project's Nightshift folder takes, its parts, and the colour against the limits. POST a `BuildClearing`: clear one worktree's build output. */
  storage: "/api/projects/:projectId/storage",
} as const;

/** The query parameters of the retention preview: `condensed` or `logs`, with any value, and `shift` naming one archive folder. */
export const RETENTION_QUERY = { condensed: "condensed", logs: "logs", shift: "shift" } as const;

/** How a project's storage figure stands. */
export const STORAGE_STATES = { unmeasured: "unmeasured", measured: "measured", failed: "failed", notSetUp: "notSetUp" } as const;
export type StorageState = (typeof STORAGE_STATES)[keyof typeof STORAGE_STATES];

/** The colour a measured figure takes against the project's limits. */
export const STORAGE_COLOURS = { none: "none", warn: "warn", alert: "alert" } as const;
export type StorageColour = (typeof STORAGE_COLOURS)[keyof typeof STORAGE_COLOURS];

/** Where the shift of a worktree stands, for the tip that names what clears it. */
export const STORAGE_STANDING = { atWork: "atWork", open: "open", finished: "finished", archived: "archived", noShift: "noShift" } as const;
export type StorageStanding = (typeof STORAGE_STANDING)[keyof typeof STORAGE_STANDING];

/** Why Cleaner may take a leftover, or leaves it. */
export const CLEAN_WHYS = ["shiftFinished", "shiftFiled", "holderExited", "noInstall", "noWatchman", "shiftResumable", "shiftWorking", "linked", "excluded", "notCleaners", "holderRuns", "holderUnknown", "installOpen", "watchmanRuns", "young"] as const;
export type CleanWhy = (typeof CLEAN_WHYS)[number];

/** Why one leftover goes or stays. */
export interface CleanReason {
  /** In the core's English. */
  readonly reason: string;
  /** What a page words `reason` from; missing from an older core. */
  readonly why?: CleanWhy;
  /** The days the settings keep temporary files for, when they are why it stays. */
  readonly keepDays?: number | null;
}

/** The room a removal gives back, in bytes: at least one figure and at most the other. They are the same where the disk can tell. */
export interface Freed {
  readonly least: number;
  readonly most: number;
}

/** One part of a worktree that can be removed: its build output, or the rest of it. */
export interface StoragePiece {
  readonly path: string;
  readonly build: boolean;
}

/** What comes back once every one of `pieces` has gone, beside what fewer of them give back: files that worktrees share go only with the last of them. */
export interface StorageGives {
  readonly pieces: readonly StoragePiece[];
  readonly freed: Freed;
}

/** A leftover Cleaner may take: a temporary file whose release, as the lifecycle table declares it, now holds. */
export interface CleanCandidate extends CleanReason {
  readonly path: string;
  /** The layout key it is. */
  readonly key: string;
  /** The room it takes. */
  readonly bytes: number;
  readonly freed: Freed;
  /** The keys it is made from. */
  readonly depends: readonly string[];
}

/** A leftover Cleaner leaves, and why: a working or resumable shift, a held lock, a link, an exclusion, a setting. */
export interface CleanSkip extends CleanReason {
  readonly path: string;
  readonly key: string;
}

/** A worktree a finished shift left, for the owner to review: Cleaner never removes one. */
export interface CleanWorktree {
  readonly path: string;
  readonly branch: string;
  /** Files changed in it and not committed. */
  readonly changes: number;
}

/** What one Cleaner pass found, and, after an apply, what it did. */
export interface CleanPass {
  readonly candidates: readonly CleanCandidate[];
  readonly skipped: readonly CleanSkip[];
  readonly worktrees: readonly CleanWorktree[];
  /** Present files Cleaner never takes: records, settings and state. */
  readonly protected: { readonly files: number; readonly kinds: number };
  readonly removed?: readonly { readonly path: string; readonly freed: Freed }[];
  readonly failed?: readonly { readonly path: string; readonly error: string }[];
  /** Candidates left because they changed between the look and the removal. */
  readonly changedSinceFound?: number;
}

export interface CleanRequest {
  /** One shift; left out, every shift of the project. */
  readonly shift?: string;
}

/** What one recorded pass did. */
export interface CleanDid {
  /** Whether it took what it found; a pass that only looked says what could go. */
  readonly removed: boolean;
  readonly files: number;
  readonly freed: Freed;
  /** Leftovers left because they changed since they were found. */
  readonly changed: number;
  readonly failed: number;
}

/** One pass a shift's log recorded. */
export interface CleanHistoryEntry {
  readonly shift: string;
  /** When the shift log says it happened, as written. */
  readonly at: string;
  /** The line of the log, in English. */
  readonly text: string;
  /** What a page words the pass from; null when the line does not say it all, and missing from an older core. */
  readonly did?: CleanDid | null;
}

/** How one thing Doctor looked at stands. */
export const HEALTH_LEVELS = { works: "works", attention: "attention", broken: "broken" } as const;
export type HealthLevel = (typeof HEALTH_LEVELS)[keyof typeof HEALTH_LEVELS];

/** The part of a project a finding is about. */
export const HEALTH_AREAS = {
  project: "project",
  shifts: "shifts",
  rules: "rules",
  hooks: "hooks",
  watchman: "watchman",
  deadline: "deadline",
  hosts: "hosts",
  records: "records",
  templates: "templates",
  versions: "versions",
} as const;
export type HealthArea = (typeof HEALTH_AREAS)[keyof typeof HEALTH_AREAS];

/**
 * What a page words one of Doctor's sentences from in its own language: a stable key and the values
 * the sentence names. A value is text that stays as it is (a shift, a path, a version, a command),
 * a moment, a phrase worded the same way, or a list of phrases.
 */
export interface HealthWords {
  readonly key: string;
  readonly values: Readonly<Record<string, HealthValue>>;
}

/** Phrases a page joins with its own "and", or its own "or" when `or` is set. */
export interface HealthList {
  readonly all: readonly HealthValue[];
  readonly or: boolean;
}

/** A moment, in seconds since 1970, which a page writes on the reader's clock. */
export interface HealthMoment {
  readonly at: number;
}

export type HealthValue = string | HealthMoment | HealthWords | HealthList;

export interface HealthFinding {
  readonly level: HealthLevel;
  readonly area: HealthArea;
  /** What Doctor found, in its own English words. */
  readonly text: string;
  /** What a page words `text` from. */
  readonly words: HealthWords;
  /** What to do about it, when something is, in Doctor's English. */
  readonly action: string | null;
  /** What a page words `action` from. */
  readonly advice: HealthWords | null;
  /** The `ns` command's arguments that make the fix, when one does; the project is added by the server. */
  readonly fix: readonly string[] | null;
  /** What only the person can decide: one choice for each shift the record may be of. Doing nothing leaves it as it is. */
  readonly choices: readonly HealthChoice[];
  /** What a copy and its built-in file say, line by line, for a finding that they differ. */
  readonly difference?: readonly ComparedLine[];
}

/** One way to settle a finding: the shift it is about, and the `ns` command's arguments that do it. */
export interface HealthChoice {
  readonly shift: string;
  readonly fix: readonly string[];
}

/** One report: a shift's, or the project's own when it keeps one shift or has no state yet. */
export interface HealthReport {
  readonly shift: string | null;
  readonly findings: readonly HealthFinding[];
}

/** How a project's health could be read. */
export const HEALTH_STATES = {
  /** Doctor answered. */
  read: "read",
  /** The project has no Nightshift state yet. */
  notSetUp: "not-set-up",
  /** Doctor could not be run for this project; the others are unaffected. */
  failed: "failed",
} as const;
export type HealthState = (typeof HEALTH_STATES)[keyof typeof HEALTH_STATES];

export interface ProjectHealth {
  readonly projectId: string;
  readonly name: string;
  readonly state: HealthState;
  readonly reports: readonly HealthReport[];
  /** Why Doctor could not be run, in English for logs, when it could not. */
  readonly detail: string | null;
}

export interface HealthResponse {
  readonly projects: readonly ProjectHealth[];
}

/** Why a worktree stays: somebody works in it, its work is not merged, its competition took another's, its item is not reviewed, checked or ticked yet, it holds changes, files that exist nowhere else, a lock, another branch, or it could not be looked at. */
export const WORKTREE_STAYS = ["inUse", "notMerged", "notTaken", "notChecked", "changes", "onlyThere", "locked", "otherBranch", "unknown"] as const;
export type WorktreeStays = (typeof WORKTREE_STAYS)[number];

/** A worktree a shift of the project has. */
export interface LeftWorktree {
  readonly path: string;
  readonly branch: string;
  /** The title of the shift it was made for. */
  readonly shift: string;
  /** That shift's id, when it is known. */
  readonly shiftId: string | null;
  /** That shift is archived. */
  readonly archived: boolean;
  /** The room it takes; null when it cannot be read. */
  readonly bytes: number | null;
  /** Null when its work is merged and nothing in it would be lost, so it can be removed. */
  readonly stays: WorktreeStays | null;
  /** The files it stays for, relative to it. */
  readonly files: readonly string[];
  /** What would be lost if the person took it away although it stays; null when it cannot be, or when nothing keeps it. */
  readonly loss: WorktreeLoss | null;
}

/** What only a worktree holds. Its branch and commits stay whatever becomes of it. */
export interface WorktreeLoss {
  /** The files, relative to it. */
  readonly files: readonly string[];
  /** Stands for exactly those files as they are now, and is sent back to say that they may go. */
  readonly approval: string;
}

/** Remove the worktree at `path`: one that nothing keeps, or, with its loss's `approval`, one that an archived shift left. */
export interface WorktreeRemovalRequest {
  readonly path: string;
  readonly approval?: string;
}

export interface LeftWorktreesResponse {
  readonly worktrees: readonly LeftWorktree[];
  /** What removing them gives back. */
  readonly gives: readonly StorageGives[];
}

/** Whether the worktree went, the command's own words, and the ones there are now. */
export interface WorktreeRemoval extends LeftWorktreesResponse {
  readonly removed: boolean;
  readonly said: string;
}

/** What runs from a worktree or holds it: a program somebody started there, an agent at work, a terminal that waits for a person, or another application. Only a program is shut down from the app. */
export const RUNNING_KINDS = { program: "program", agent: "agent", terminal: "terminal", other: "other" } as const;
export type RunningKind = (typeof RUNNING_KINDS)[keyof typeof RUNNING_KINDS];

/** One address a program answers at. */
export interface RunningAddress {
  /** The host and port, as a person reads them. */
  readonly at: string;
  /** The page a browser opens there; null when none was found. */
  readonly url: string | null;
}

/** One thing that runs from a worktree of a shift. */
export interface Running {
  /** Names this very process, and no later one. */
  readonly id: string;
  readonly kind: RunningKind;
  readonly name: string;
  /** The worktree's folder, as `LeftWorktree` names it. */
  readonly worktree: string;
  /** The shift the worktree was made for, when it is known. */
  readonly shiftId: string | null;
  readonly addresses: readonly RunningAddress[];
}

export interface RunningResponse {
  readonly running: readonly Running[];
}

/** Shut a program down with everything it started: it is asked to close, or with `force` ended at once. */
export interface ProgramStop {
  readonly id: string;
  readonly force?: boolean;
}

/** How it went, and what runs now. */
export interface ProgramStopped extends RunningResponse {
  /** The id of what still runs of it although it was asked to close; null once nothing does. */
  readonly refused: string | null;
}

/** A support file that was saved. */
export interface SupportFile {
  /** Where it is, relative to the project. */
  readonly path: string;
}

/** The fix to run: the arguments one of the project's current findings names, exactly. */
export interface RepairRequest {
  readonly fix: readonly string[];
}

/** How a repair ended: it did what it does, it would not run, only the person can choose, something it was to move is still where it was, or it could not run. */
export const REPAIR_OUTCOMES = { done: "done", refused: "refused", choose: "choose", incomplete: "incomplete", failed: "failed" } as const;
export type RepairOutcome = (typeof REPAIR_OUTCOMES)[keyof typeof REPAIR_OUTCOMES];

/** The longest happened, steps or error a problem report may carry. */
export const PROBLEM_REPORT_FIELD_MAX = 20_000;

/** The kinds of private detail a problem report takes out, as its text names them. */
export const PROBLEM_REPORT_KINDS = {
  project: "project",
  folder: "folder",
  shift: "shift",
  person: "person",
  email: "email",
  address: "address",
  key: "key",
} as const;
export type ProblemReportKind = (typeof PROBLEM_REPORT_KINDS)[keyof typeof PROBLEM_REPORT_KINDS];

/** What the person or the agent says happened, for the repository's bug form. */
export interface ProblemReportRequest {
  /** The agent the report is about; left out, every installed one. */
  readonly host?: string;
  readonly happened: string;
  readonly steps: string;
  readonly error: string;
}

/** The form's address, every required field, and the kinds of private detail that were taken out. */
export interface ProblemReportResponse {
  readonly url: string;
  readonly fields: {
    readonly title: string;
    readonly harness: string;
    readonly version: string;
    readonly "host-version": string;
    readonly environment: string;
    readonly "what-happened": string;
    readonly repro: string;
  };
  readonly removed: readonly ProblemReportKind[];
}

/** What the repair said, and the project's findings after it. */
export interface RepairResponse {
  readonly done: boolean;
  readonly outcome: RepairOutcome;
  /** The command's own lines. */
  readonly said: string;
  /** The program that kept a shift from moving to the archive, empty when it is not known; null when none did. */
  readonly heldBy: string | null;
  readonly health: ProjectHealth;
}

/** The kinds of history retention governs, as the rules file's `retention.policies` name them. */
export const RETENTION_CATEGORIES = ["filedShifts", "runtimeLogs", "evidence", "receipts", "historyDetail"] as const;
export type RetentionCategory = (typeof RETENTION_CATEGORIES)[number];

/** Why retention keeps an item a policy would expire. */
export const RETENTION_PROTECTIONS = ["active", "referenced", "disputed", "recoveryCritical", "signed", "pinned", "notCovered"] as const;
export type RetentionProtection = (typeof RETENTION_PROTECTIONS)[number];

/** Where an item's age is read from: its shift's recorded end, the date its folder is named for, or its last change. */
export const RETENTION_AGE_SOURCES = ["ended", "name", "modified"] as const;
export type RetentionAgeSource = (typeof RETENTION_AGE_SOURCES)[number];

/** One policy of the rules file's `retention` block; a limit of zero, or none, keeps everything. */
export interface RetentionPolicy {
  /** How the preview names it: `archiveDays`, `runtimeLogDays` or `policies[N]`. */
  readonly name: string;
  readonly category: RetentionCategory;
  /** A path pattern under the records folder, `*` matching any run of characters; `*` covers the whole category. */
  readonly scope: string;
  readonly maxAgeDays?: number;
  readonly maxBytes?: number;
  readonly maxCount?: number;
}

/** The retention settings in force. */
export interface RetentionSettings {
  readonly runtimeLogDays: number;
  readonly archiveDays: number;
  /** Every policy, the two day settings first. */
  readonly policies: readonly RetentionPolicy[];
  /** Path patterns never candidates. */
  readonly exclude: readonly string[];
  /** Path patterns always kept. */
  readonly pin: readonly string[];
}

/** Actual storage of one category. Evidence and receipts are counted inside their filed shifts as well. */
export interface RetentionStorage {
  readonly category: RetentionCategory;
  readonly items: number;
  readonly files: number;
  readonly bytes: number;
}

/** One item the policies expire, with everything weighed before approving it. */
export interface RetentionCandidate {
  /** Its absolute path. */
  readonly path: string;
  /** The archive folder of the filed shift it is, or is a part of; null for anything else. */
  readonly folder: string | null;
  readonly category: RetentionCategory;
  /** Each limit that expires it, as `archiveDays=30` or `policies[0].maxCount=3`. */
  readonly rule: string;
  readonly reason: string;
  /** What a page words each sentence of `reason` from. */
  readonly reasonWords: readonly HealthWords[];
  /** The room it takes. */
  readonly bytes: number;
  readonly freed: Freed;
  readonly files: number;
  /** The absolute path of every file that goes with it. */
  readonly contents: readonly string[];
  readonly ageDays: number | null;
  readonly ageFrom: RetentionAgeSource | null;
  /** What an apply checks it still is; an apply removes it only with the same fingerprint. */
  readonly fingerprint: string;
  /** Absolute paths of the records that link to it: indexes, or records going with it. */
  readonly dependencies: readonly string[];
  /** Whether Git tracks any of it. Removing it locally leaves it in Git history and in other clones. */
  readonly tracked: boolean;
  /** The repositories that track it, by role: `the receipts repository`, `the project repository`. */
  readonly trackedIn: readonly string[];
  /** What removing it means for other clones, in words a person reads. */
  readonly collaborators: string;
  /** What a page words each sentence of `collaborators` from. */
  readonly collaboratorWords: readonly HealthWords[];
  /** Whether a verified export holds it as it is now. */
  readonly exported: boolean;
  /** The export that holds it, when one does. */
  readonly exportedTo: string | null;
}

/** An item a policy would expire that retention keeps, and why. */
export interface RetentionProtected {
  readonly path: string;
  /** The archive folder of the filed shift it is, or is a part of; null for anything else. */
  readonly folder: string | null;
  readonly category: RetentionCategory;
  readonly why: RetentionProtection;
  /** What keeps it, in the core's English. */
  readonly detail: string;
  /** What a page words `detail` from. */
  readonly words: HealthWords;
}

/** An item an exclusion keeps out of every policy. */
export interface RetentionExcluded {
  readonly path: string;
  readonly category: RetentionCategory;
  readonly pattern: string;
}

/** A path retention left as it was, and why. */
export interface RetentionSkipped {
  readonly path: string;
  /** Why, in the core's English. */
  readonly reason: string;
  /** What a page words `reason` from. */
  readonly words: HealthWords;
}

/** A link in a kept record whose target is gone: expired by retention on a date, or missing. */
export interface RetentionMissing {
  readonly from: string;
  readonly to: string;
  /** When retention expired it; `null` when retention never did, so the evidence is missing. */
  readonly expiredOn: string | null;
}

export interface RetentionPreview {
  /** The shift that is armed, `workspace` for a single-shift layout; nothing is removed while one is. */
  readonly armed: string | null;
  readonly settings: RetentionSettings;
  /** Settings that cannot be read or are not applied, each saying what retention does instead. */
  readonly problems: readonly string[];
  /** What a page words each of `problems` from, in the same order. */
  readonly problemWords: readonly HealthWords[];
  readonly storage: readonly RetentionStorage[];
  readonly candidates: readonly RetentionCandidate[];
  readonly protected: readonly RetentionProtected[];
  readonly excluded: readonly RetentionExcluded[];
  /** Paths under the archive root retention does not read as history. */
  readonly skipped: readonly RetentionSkipped[];
  readonly missing: readonly RetentionMissing[];
}

/** The candidates the person approved, each as the preview showed it. */
export interface RetentionApplyRequest {
  /** The candidates are those of the `?condensed` preview. */
  readonly condensed?: true;
  /** The candidates are those of the `?logs` preview. */
  readonly logs?: true;
  /** One filed shift's archive folder; every other shift is left out. */
  readonly shift?: string;
  readonly approved: readonly Pick<RetentionCandidate, "path" | "fingerprint">[];
}

export interface RetentionApplied {
  /** Each approved candidate removed; `missing` when it was already gone, recorded as missing, not expired. */
  readonly removed: readonly { readonly path: string; readonly freed: Freed; readonly missing: boolean }[];
  /** Each approved candidate left: it changed, became unsafe or gained a reference since the preview. */
  readonly skipped: readonly RetentionSkipped[];
  readonly failed: readonly { readonly path: string; readonly error: string; readonly words: HealthWords }[];
}

export interface RetentionExportRequest {
  /** The folder the archive is written to, outside the records folder. */
  readonly dir: string;
  /** The candidates to export; left out, every candidate of the preview. */
  readonly approved?: readonly Pick<RetentionCandidate, "path" | "fingerprint">[];
}

export interface RetentionExported {
  /** The archive, named only once it was read back and matched its manifest. */
  readonly archive: string;
  readonly files: number;
  readonly verified: boolean;
  readonly items: readonly string[];
  readonly skipped: readonly RetentionSkipped[];
}

export interface RetentionRestoreRequest {
  readonly archive: string;
}

export interface RetentionRestored {
  readonly archive: string;
  readonly files: number;
  readonly verified: boolean;
  readonly restored: readonly string[];
  /** Files left as they were: already there unchanged, or a different file is there and restore never overwrites. */
  readonly skipped: readonly RetentionSkipped[];
}

/** The four parts a project's Nightshift folder is made of. They add up to the total. */
export interface StorageParts {
  readonly worktrees: number;
  readonly build: number;
  readonly logs: number;
  readonly records: number;
}

/** One worktree's own figures, with the shift it belongs to. */
export interface StorageTree {
  readonly path: string;
  readonly bytes: number;
  readonly build: number;
  /** Its build output is being cleared now. */
  readonly clearing: boolean;
  readonly shift: string;
  /** The shift's id, when it is known. */
  readonly shiftId: string | null;
  readonly standing: StorageStanding;
}

/** How much room a project's Nightshift folder takes, as the Health page, the Projects badge and the size line read it. */
export interface ProjectStorage {
  readonly state: StorageState;
  readonly bytes: number | null;
  readonly at: number | null;
  /** Something changed since or the figure is old, so a new one is being measured. */
  readonly due: boolean;
  readonly colour: StorageColour;
  readonly warnAt: number;
  readonly alertAt: number;
  readonly parts: StorageParts | null;
  readonly trees: readonly StorageTree[];
  readonly gives: readonly StorageGives[];
}

/** Clear the build output of the worktree at `path`; the worktree itself stays. */
export interface BuildClearing {
  readonly path: string;
}

/** What clearing build output did. */
export interface BuildCleared {
  /** Why nothing was removed; null when the clear ran. */
  readonly stays: WorktreeStays | null;
  /** The room it gave back. */
  readonly freed: Freed;
  /** How many files, folders and links went; none when it was cleared before. */
  readonly removed: number;
  /** What stayed in the same folders, relative to the worktree. */
  readonly kept: readonly string[];
  /** What could not be removed, with why. */
  readonly failed: readonly string[];
}
