import type { CatalogCopy } from "./catalogs.js";
import type { RunningFigures } from "./computer-use.js";
import type { HealthWords } from "./health.js";

export const PROJECT_STATES = {
  ready: "ready",
  /** It holds the records of an earlier version: `ns migrate-state --apply` moves them, and nothing of it is read before. */
  older: "older",
  missing: "missing",
  notSetUp: "not-set-up",
  /** The folder chosen for its records cannot be used: `records.trouble` says why. Nothing is read, and no folder is made in its place. */
  recordsGone: "records-gone",
  /** Its own link, which came through Git, leads outside it and waits for the person to accept it. */
  linkWaits: "link-waits",
} as const;

export type ProjectState = (typeof PROJECT_STATES)[keyof typeof PROJECT_STATES];

/** What chose a project's records folder, the first of these that is set: the person's own project list, the project's link, the default. */
export const RECORDS_CHOSEN_BY = { list: "list", link: "link", default: "default" } as const;
export type RecordsChosenBy = (typeof RECORDS_CHOSEN_BY)[keyof typeof RECORDS_CHOSEN_BY];

/** Why the folder chosen for a project's records cannot be used. */
export const RECORDS_TROUBLES = {
  /** It is not there. When `left` names a folder, that one holds records of the project: a move to the chosen one was cut short, or the project used it before. */
  gone: "gone",
  /** The project's link does not name one folder. */
  badLink: "bad-link",
  /** The project's own link leads outside it, and the person has not accepted it. */
  unaccepted: "unaccepted",
} as const;
export type RecordsTroubleKind = (typeof RECORDS_TROUBLES)[keyof typeof RECORDS_TROUBLES];

export interface RecordsTrouble {
  readonly kind: RecordsTroubleKind;
  /** What is wrong, in the core's English. */
  readonly said: string;
  /** The command that puts it right. */
  readonly command: string;
  /** Where the records still are after a move to the folder was cut short; the same move finishes it. */
  readonly left: string | null;
}

/** Where a project keeps its records. */
export interface ProjectRecords {
  /** The whole path of the folder; for a link that names no folder, of the link. */
  readonly folder: string;
  /** The folder as a person reads it: its path in the project, or in full when it is outside. No `/` ends it. */
  readonly name: string;
  readonly chosenBy: RecordsChosenBy;
  /** The folder the project's link names, when the person's list names a different one. */
  readonly other: string | null;
  /** The project's other folders that still hold records, such as one left by starting fresh; the last one left first. */
  readonly before: readonly string[];
  /** Null while the folder can be used. */
  readonly trouble: RecordsTrouble | null;
}

export interface ProjectSummary {
  readonly id: string;
  /** The ids of the project's other folders on the list, such as a repository whose link names it. A core that does not tell sends none. */
  readonly otherIds?: readonly string[];
  readonly name: string;
  readonly path: string;
  /** Where its records are. A core that does not tell sends the folder's name alone, or nothing. */
  readonly records?: ProjectRecords | string;
  readonly state: ProjectState;
}

/** Paths the projects area serves besides the list itself. */
export const PROJECT_PATHS = {
  /** GET a `FolderListing` of `?path=`, or of the person's home; `?files=1` lists its files too. */
  folders: "/api/projects/folders",
  add: "/api/projects/add",
  remove: "/api/projects/remove",
  found: "/api/projects/found",
  /** GET what is going on in every ready project: a `ProjectsOverview`. */
  overview: "/api/projects/overview",
  /** POST a `SetupRequest`: set a listed project up by `ns setup-project`. */
  setup: "/api/projects/setup",
  /** POST a `MigrateRequest`: preview the migration of a project's records, or do it, by `ns migrate-state`. */
  migrate: "/api/projects/migrate",
  /** POST a `StopToMigrateRequest`: stop a shift that stands in the way of a migration, as `ns stop-shift` does. Answers a `MigrateResponse`, what migrating comes to now. */
  stopToMigrate: "/api/projects/migrate/stop-shift",
  /** POST a `RecordsRequest`: preview a change of a project's records folder, or do it. */
  records: "/api/projects/records",
  /** POST an `AcceptLinkRequest`: accept the project's own link that leads outside it. Only the person's own click does. */
  acceptLink: "/api/projects/records/accept-link",
} as const;

/** One shift, as an overview names it. */
export interface OverviewShift {
  readonly shift: string;
  readonly itemsDone: number;
  readonly items: number;
  /** It is meant to run, and whoever worked it is gone. */
  readonly nobodyAtWork: boolean;
  /** The item a running shift works on. */
  readonly workingOn: string | null;
  /** When its log last moved, as an ISO time; null when it says none. */
  readonly lastActivityAt: string | null;
  /** The app's path to it. */
  readonly link: string;
}

/** What is going on in one project. */
export interface ProjectOverview {
  readonly projectId: string;
  readonly running: readonly OverviewShift[];
  readonly openDecisions: { readonly total: number; readonly link: string };
  readonly openFindings: { readonly total: number; readonly link: string };
  /** What is kept for a later shift, and Hunt's parked orders. */
  readonly draftsWaiting: { readonly drafts: number; readonly ideas: number; readonly orders: number; readonly link: string };
  readonly plansWaiting: readonly { readonly plan: string; readonly link: string }[];
  /** The latest shift that is not running; null when there was none. */
  readonly lastShift: OverviewShift | null;
  /** Its settings file is there and cannot be used, so no shift can start until it is put right. */
  readonly settingsDamaged: boolean;
  /** What its running shifts use of the computer together, as `ProjectComputerUse.now` tells it. */
  readonly computer: RunningFigures | null;
  /** The earliest time its records give, and the latest one of a shift, a plan, a draft or a decision, in UTC; null when none gives any. */
  readonly created: string | null;
  readonly updated: string | null;
}

export interface ProjectsOverview {
  readonly projects: readonly ProjectOverview[];
  /** The ready projects whose records could not be read; the others answer all the same. */
  readonly unreadable: readonly { readonly projectId: string; readonly project: string }[];
}

/** What a person chooses when a project is set up; the first of each is the shipped value. */
export const SETUP_CHOICES = {
  mode: ["repository", "artifact"],
  verificationProfile: ["fast", "balanced", "strict"],
  execution: ["run-direct", "review-first"],
  toolingPolicy: ["auto-add", "review-missing", "existing-tools"],
} as const;
export type SetupChoice = keyof typeof SETUP_CHOICES;

/** The choices that differ from the shipped ones; whatever is left out keeps its shipped value. */
export interface SetupRequest {
  readonly projectId: string;
  /** Left out, the folder decides: a Git repository works as one, a folder of notes as artifacts. */
  readonly mode?: (typeof SETUP_CHOICES.mode)[number];
  readonly verificationProfile?: (typeof SETUP_CHOICES.verificationProfile)[number];
  readonly execution?: (typeof SETUP_CHOICES.execution)[number];
  readonly toolingPolicy?: (typeof SETUP_CHOICES.toolingPolicy)[number];
  /** The hours a composed shift runs, or null for one that ends with its list. */
  readonly hours?: number | null;
  /** Each shift works in a Git worktree of its own. */
  readonly worktree?: boolean;
  /** A Builder's worktree goes by itself once its work is merged and nobody uses it; true when left out. */
  readonly autoRemoveMergedWorktrees?: boolean;
  /** Where the records are kept, as `RecordsRequest.folder` names it; the default folder when left out. */
  readonly recordsFolder?: string;
}

export interface SetupResponse {
  /** False when a step refused; `said` names it. */
  readonly done: boolean;
  /** The command's own lines. */
  readonly said: string;
  readonly project: ProjectSummary;
}

export interface MigrateRequest {
  readonly projectId: string;
  /** The `id` of each `CatalogCopy` that goes although the project's team gets it through Git. */
  readonly teamCopies?: readonly string[];
  /** False previews and changes nothing. */
  readonly apply: boolean;
}

export interface StopToMigrateRequest {
  readonly projectId: string;
  /** The name of a `ShiftAtWork`. */
  readonly shift: string;
}

/** A shift that works in a project's records now. */
export interface ShiftAtWork {
  /** Its name; empty for the one shift an early version kept. */
  readonly shift: string;
  /** It was told to stop, and whoever works on it has not left yet. */
  readonly stopping: boolean;
}

/** What migrating a project's records changes, or changed. */
export interface MigrateResponse {
  /** The project's records are at their current places. */
  readonly done: boolean;
  /** Nothing stands in the way of migrating. */
  readonly able: boolean;
  /** The shifts at work, which have to be stopped first. */
  readonly atWork: readonly ShiftAtWork[];
  readonly moves: number;
  /** The punch lists kept in one file that become a contract and a file for each item. */
  readonly lists: number;
  /** The contracts of an earlier version that keep only the person's own words. */
  readonly contracts: number;
  readonly settings: number;
  readonly links: number;
  /** The decisions in the lists of filed shifts that get files of their own. */
  readonly decisions: number;
  /** The snags written as lines of a log that get files of their own. */
  readonly snags: number;
  /** What the project keeps of the catalogs that one set for every project makes unneeded, or that differs from it. */
  readonly copies: readonly CatalogCopy[];
  /** The command's own lines: every change, or what stands in the way. */
  readonly said: string;
  readonly project: ProjectSummary;
}

/** How a project's records folder changes. */
export const RECORDS_WAYS = {
  /** The whole folder goes to the new name or place. */
  move: "move",
  /** A new folder is set up as for a new project, and the old one is left untouched. */
  fresh: "fresh",
  /** A folder that already holds records is used, such as one left by starting fresh. */
  use: "use",
} as const;
export type RecordsWay = (typeof RECORDS_WAYS)[keyof typeof RECORDS_WAYS];

export interface RecordsRequest {
  readonly projectId: string;
  readonly way: RecordsWay;
  /** A name, or a path without its top, is a folder in the project; a whole path, or one from `~`, is a folder anywhere. */
  readonly folder: string;
  /** Write the project's link relative and leave it for the person to commit, so whoever clones the project finds the same folder. */
  readonly shareLink?: boolean;
  /** False previews and changes nothing. */
  readonly apply: boolean;
}

/** What changing a project's records folder does, or did. */
export interface RecordsResponse {
  /** The project uses the folder now. */
  readonly done: boolean;
  /** Nothing stands in the way. */
  readonly able: boolean;
  /** The shifts at work that stand in the way, by name. */
  readonly atWork: readonly string[];
  readonly from: string;
  readonly to: string;
  /** What changes, or changed, line by line; or what stands in the way, in the core's English. */
  readonly said: string;
  /** What a page words `said` from while something stands in the way; null for a change that failed on the way, and left out by a core that has no words for it. */
  readonly why?: HealthWords | null;
  readonly project: ProjectSummary;
}

export interface AcceptLinkRequest {
  readonly projectId: string;
  /** The folder the person was shown; a link that leads elsewhere by now is not accepted. */
  readonly folder: string;
}

export interface AcceptLinkResponse {
  readonly project: ProjectSummary;
}

/** One folder a person can pick. */
export interface FolderEntry {
  readonly name: string;
  readonly path: string;
  /** The folder already holds Nightshift's records. */
  readonly hasNightshift: boolean;
  /** The id of the listed project the folder is; null, or nothing from a core that does not tell, when it is none. */
  readonly projectId?: string | null;
}

/** The query parameter that has a folder's files listed too, and what is hidden of both, such as `.env.test`. */
export const FOLDER_FILES_PARAM = "files" as const;

/** A folder's subfolders, where to go up, and the person's home to jump to. */
export interface FolderListing {
  readonly path: string;
  readonly parent: string | null;
  readonly home: string;
  /** The id of the listed project the folder itself is, as an entry's. */
  readonly projectId?: string | null;
  readonly entries: readonly FolderEntry[];
  /** Its files; left out unless they were asked for. */
  readonly files?: readonly Pick<FolderEntry, "name" | "path">[];
}

/** What adding a folder came to. */
export const ADD_OUTCOMES = {
  added: "added",
  /** The folder is a project that was on the list before, under this folder or another. */
  already: "already",
  /** The folder is inside a project that has records, and was not added: `project` is that one, listed or not. */
  inside: "inside",
} as const;
export type AddOutcome = (typeof ADD_OUTCOMES)[keyof typeof ADD_OUTCOMES];

export interface AddProjectRequest {
  readonly path: string;
  /** Add a folder inside a project as a project of its own. */
  readonly own?: boolean;
}

export interface AddProjectResponse {
  readonly project: ProjectSummary;
  /** A core that does not tell adds every folder. */
  readonly outcome?: AddOutcome;
}

/** A Nightshift project an agent has worked in that the person's list does not hold yet. */
export interface FoundProject {
  readonly name: string;
  readonly path: string;
}

export interface FoundProjectsResponse {
  readonly projects: readonly FoundProject[];
}

export interface ProjectsResponse {
  readonly listPath: string;
  /** The person's home folder, which a path shows as `~`; null when there is none, and nothing from a core that does not say. */
  readonly home?: string | null;
  readonly projects: readonly ProjectSummary[];
}
