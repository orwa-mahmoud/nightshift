import type { ComputerFigures } from "./computer-use.js";

export const PROJECT_STATES = {
  ready: "ready",
  /** It holds the records of an earlier version: `ns migrate-state --apply` moves them, and nothing of it is read before. */
  older: "older",
  missing: "missing",
  notSetUp: "not-set-up",
} as const;

export type ProjectState = (typeof PROJECT_STATES)[keyof typeof PROJECT_STATES];

export interface ProjectSummary {
  readonly id: string;
  readonly name: string;
  readonly path: string;
  /** Its records folder as a person reads it: its path in the project, or in full when it is outside. No `/` ends it. */
  readonly records: string;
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
  readonly computer: Omit<ComputerFigures, "disk"> | null;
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
  /** False previews and changes nothing. */
  readonly apply: boolean;
}

/** What migrating a project's records changes, or changed. */
export interface MigrateResponse {
  /** The project's records are at their current places. */
  readonly done: boolean;
  /** Nothing stands in the way of migrating. */
  readonly able: boolean;
  /** The shifts at work, which are stopped first; an empty name is the one shift an early version kept. */
  readonly atWork: readonly string[];
  readonly moves: number;
  readonly settings: number;
  readonly links: number;
  /** The decisions in the lists of filed shifts that get files of their own. */
  readonly decisions: number;
  /** The command's own lines: every change, or what stands in the way. */
  readonly said: string;
  readonly project: ProjectSummary;
}

/** One folder a person can pick. */
export interface FolderEntry {
  readonly name: string;
  readonly path: string;
  /** The folder already holds Nightshift's records. */
  readonly hasNightshift: boolean;
}

/** The query parameter that has a folder's files listed too, and what is hidden of both, such as `.env.test`. */
export const FOLDER_FILES_PARAM = "files" as const;

/** A folder's subfolders, where to go up, and the person's home to jump to. */
export interface FolderListing {
  readonly path: string;
  readonly parent: string | null;
  readonly home: string;
  readonly entries: readonly FolderEntry[];
  /** Its files; left out unless they were asked for. */
  readonly files?: readonly Pick<FolderEntry, "name" | "path">[];
}

export interface AddProjectResponse {
  readonly project: ProjectSummary;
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
  readonly projects: readonly ProjectSummary[];
}
