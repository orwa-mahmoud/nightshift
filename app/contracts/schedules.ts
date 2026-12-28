/** How one start of a schedule ended, as its records spell it. */
export const START_OUTCOMES = { done: "done", stopped: "stopped", skipped: "skipped", missed: "missed", failed: "failed" } as const;
export type ScheduleStartOutcome = (typeof START_OUTCOMES)[keyof typeof START_OUTCOMES];

export const SCHEDULE_SCOPES = { project: "project", person: "person" } as const;
export type ScheduleScope = (typeof SCHEDULE_SCOPES)[keyof typeof SCHEDULE_SCOPES];

export const CADENCES = ["minutes", "hours", "daily", "weekly", "monthly", "once"] as const;
/** The weekday names a weekly schedule lists, in the order `Date.getDay()` numbers them. */
export const WEEKDAYS = ["sun", "mon", "tue", "wed", "thu", "fri", "sat"] as const;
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
  /** The agent it runs on, as `host` or `host/connection`; null runs on its plan's own Coordinator, else on the schedule default. */
  readonly host: string | null;
  readonly model: string | null;
  readonly effort: string | null;
  /** What a prompt's agent may reach with no one to answer it; null is the project. */
  readonly access: ScheduleAccess | null;
  /** The next time it runs, while the app is open; null when paused or never again. */
  readonly nextDue: string | null;
  /** When it was made, in UTC. */
  readonly created: string;
  /** When its file last changed, in UTC; null when the file does not say. */
  readonly updated: string | null;
  readonly running: boolean;
  readonly file: string;
  readonly fields: ScheduleSet;
}

/** The rest of what a schedule was set to, as the form that changes it opens with; null where nothing was set. */
export interface ScheduleSet {
  readonly every: number | null;
  readonly time: string | null;
  readonly weekdays: readonly string[];
  readonly monthday: number | null;
  readonly date: string | null;
  readonly timezone: string | null;
  readonly prompt: string | null;
  readonly plan: string | null;
  readonly skill: string | null;
  readonly context: string | null;
  readonly overlap: "skip" | "queue";
  readonly missed: "run" | "skip";
  /** The longest one run may take, in minutes. */
  readonly limit: number | null;
}

/** One run of a schedule: one time it went off. */
export interface ScheduleStart {
  readonly id: string;
  readonly started: string;
  readonly ended: string | null;
  readonly outcome: ScheduleStartOutcome | null;
  readonly tokens: number | null;
  readonly session: string | null;
  readonly shift: string | null;
}

/** A run beside the schedule it was a run of. */
export interface ScheduleRun extends ScheduleStart {
  readonly schedule: Pick<ScheduleSummary, "id" | "name" | "scope" | "projectId">;
}

export interface ScheduleRunsResponse {
  /** Every schedule's runs, newest first. */
  readonly runs: readonly ScheduleRun[];
  /** The schedules whose runs could not be read, by name. */
  readonly unread: readonly string[];
}

/** What a change sets on a schedule. A field left out stays; an empty text takes its value off. */
export type ScheduleChange = Readonly<Record<string, string | number | readonly string[]>>;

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
  /** The past runs of one schedule. */
  starts: "/api/schedules/starts",
  /** GET: the past runs of every schedule. */
  runs: "/api/schedules/runs",
  action: (verb: "change" | "pause" | "resume" | "remove" | "run") => `/api/schedules/${verb}`,
} as const;
