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
} as const;

/** How one thing Doctor looked at stands. */
export const HEALTH_LEVELS = { works: "works", attention: "attention", broken: "broken" } as const;
export type HealthLevel = (typeof HEALTH_LEVELS)[keyof typeof HEALTH_LEVELS];

/** The part of a project a finding is about. */
export const HEALTH_AREAS = {
  project: "project",
  runs: "runs",
  rules: "rules",
  hooks: "hooks",
  watchman: "watchman",
  deadline: "deadline",
  hosts: "hosts",
  records: "records",
} as const;
export type HealthArea = (typeof HEALTH_AREAS)[keyof typeof HEALTH_AREAS];

export interface HealthFinding {
  readonly level: HealthLevel;
  readonly area: HealthArea;
  /** What Doctor found, in its own words. */
  readonly text: string;
  /** What to do about it, when something is. */
  readonly action: string | null;
  /** The `ns` command's arguments that make the fix, when one does; the project is added by the server. */
  readonly fix: readonly string[] | null;
}

/** One report: a run's, or the project's own when it keeps one shift or has no state yet. */
export interface HealthReport {
  readonly run: string | null;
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

/** The fix to run: the arguments one of the project's current findings names, exactly. */
export interface RepairRequest {
  readonly fix: readonly string[];
}

/** What the repair said, and the project's findings after it. */
export interface RepairResponse {
  readonly done: boolean;
  /** The command's own lines. */
  readonly said: string;
  readonly health: ProjectHealth;
}
