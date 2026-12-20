/** How one start of a schedule ended, as its records spell it. */
export const START_OUTCOMES = { done: "done", stopped: "stopped", skipped: "skipped", missed: "missed", failed: "failed" } as const;
export type ScheduleStartOutcome = (typeof START_OUTCOMES)[keyof typeof START_OUTCOMES];

export const SCHEDULE_SCOPES = { project: "project", person: "person" } as const;
export type ScheduleScope = (typeof SCHEDULE_SCOPES)[keyof typeof SCHEDULE_SCOPES];

export const CADENCES = ["minutes", "hours", "daily", "weekly", "monthly", "once"] as const;
/** The weekday names a weekly schedule lists, in the order `Date.getDay()` numbers them. */
export const WEEKDAYS = ["sun", "mon", "tue", "wed", "thu", "fri", "sat"] as const;
export type Weekday = (typeof WEEKDAYS)[number];
export type Cadence = (typeof CADENCES)[number];

/**
 * What a scheduled prompt's agent may reach with no one to answer it. `project`: it works in the
 * project and its git history and never asks, and what reaches past them, the network included,
 * is refused. `full`: its sandbox is lifted.
 */
export const SCHEDULE_ACCESS = { project: "project", full: "full" } as const;
export type ScheduleAccess = (typeof SCHEDULE_ACCESS)[keyof typeof SCHEDULE_ACCESS];

export interface ScheduleSummary {
  readonly id: string;
  readonly scope: ScheduleScope;
  readonly projectPath: string | null;
  /** The app's id for the schedule's project; null for a person-wide schedule. */
  readonly projectId: string | null;
  readonly name: string;
  readonly active: boolean;
  readonly cadence: Cadence;
  /** A prompt's conversation, a plan's shift, or Cleaner on the project with no agent. */
  readonly kind: "prompt" | "plan" | "clean";
  /** For a cleanup schedule: apply removes what Cleaner finds; preview records it. */
  readonly clean: "preview" | "apply" | null;
  /** The agent it runs on, as `host` or `host/connection`; null runs on the schedule default. */
  readonly host: string | null;
  readonly model: string | null;
  readonly effort: string | null;
  /** What a prompt's agent may reach with no one to answer it; null is the project. */
  readonly access: ScheduleAccess | null;
  /** The next time it runs, while the app is open; null when paused or never again. */
  readonly nextDue: string | null;
  readonly running: boolean;
  readonly file: string;
}

/** One time a schedule started its work. */
export interface ScheduleStart {
  readonly id: string;
  readonly started: string;
  readonly ended: string | null;
  readonly outcome: ScheduleStartOutcome | null;
  readonly tokens: number | null;
  readonly session: string | null;
  readonly shift: string | null;
}

export interface ScheduleStartsResponse {
  /** Newest first. */
  readonly starts: readonly ScheduleStart[];
}

export interface SchedulesResponse {
  readonly schedules: readonly ScheduleSummary[];
  readonly problems: readonly { readonly file: string; readonly reason: string }[];
  /** Schedules run only while the app runs; the screen says so. */
  readonly runsOnlyWhileAppIsOpen: true;
}

/** What a person or an agent sets on a schedule; the plugin's `ns schedule` flags, by name. */
export interface ScheduleFields {
  readonly name?: string;
  readonly cadence?: Cadence;
  readonly every?: number;
  readonly time?: string;
  readonly weekdays?: readonly string[];
  readonly monthday?: number;
  readonly date?: string;
  readonly timezone?: string;
  readonly prompt?: string;
  readonly plan?: string;
  /** A cleanup schedule: Cleaner on the project, previewing or applying, with no agent. */
  readonly clean?: "preview" | "apply";
  readonly skill?: string;
  readonly context?: string;
  readonly host?: string;
  readonly model?: string;
  readonly effort?: string;
  readonly access?: ScheduleAccess;
  readonly overlap?: "skip" | "queue";
  readonly missed?: "run" | "skip";
  readonly limit?: number;
  readonly projects?: readonly string[];
}

export interface ScheduleTarget {
  readonly scope: ScheduleScope;
  /** The project a project schedule belongs to, by the app's project id. */
  readonly projectId?: string;
}

export const SCHEDULE_PATHS = {
  schedules: "/api/schedules",
  /** The past starts of one schedule. */
  starts: "/api/schedules/starts",
  action: (verb: "change" | "pause" | "resume" | "remove" | "run") => `/api/schedules/${verb}`,
} as const;
