export const PROJECT_STATES = {
  ready: "ready",
  missing: "missing",
  notSetUp: "not-set-up",
} as const;

export type ProjectState = (typeof PROJECT_STATES)[keyof typeof PROJECT_STATES];

export interface ProjectSummary {
  readonly id: string;
  readonly name: string;
  readonly path: string;
  readonly state: ProjectState;
}

/** Paths the projects area serves besides the list itself. */
export const PROJECT_PATHS = {
  folders: "/api/projects/folders",
  add: "/api/projects/add",
  remove: "/api/projects/remove",
  found: "/api/projects/found",
} as const;

/** One folder a person can pick as a project. */
export interface FolderEntry {
  readonly name: string;
  readonly path: string;
  /** The folder already holds Nightshift's records. */
  readonly hasNightshift: boolean;
}

/** A folder's subfolders, where to go up, and the person's projects to jump to. */
export interface FolderListing {
  readonly path: string;
  readonly parent: string | null;
  readonly home: string;
  readonly entries: readonly FolderEntry[];
  /** True when the folder held more subfolders than the app lists. */
  readonly cut: boolean;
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
