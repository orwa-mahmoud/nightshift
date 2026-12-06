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

export interface ProjectsResponse {
  readonly listPath: string;
  readonly projects: readonly ProjectSummary[];
}
