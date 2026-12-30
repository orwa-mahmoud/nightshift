/** A measured figure. Null means the records did not report it; zero is a measurement. */
export interface UsageTotals {
  readonly workingSeconds: number | null;
  readonly pausedSeconds: number | null;
  readonly pauses: readonly PauseTotal[];
  readonly input: number | null;
  readonly cacheWrite: number | null;
  readonly cacheRead: number | null;
  readonly output: number | null;
  readonly reasoning: number | null;
}

export interface PauseTotal {
  readonly reason: string;
  readonly seconds: number;
}

export interface ProjectUsage {
  readonly projectId: string;
  readonly name: string;
  readonly totals: UsageTotals;
}

export interface ShiftUsage {
  readonly projectId: string;
  /** The name it had while it was live. */
  readonly shift: string;
  /** Its id in the app, which its page opens at, live or filed. */
  readonly id: string;
  /** What its list is headed with; null when its records hold no list. */
  readonly title: string | null;
  readonly filed: boolean;
  readonly teammate: string | null;
  readonly totals: UsageTotals;
}

export interface ModelUsage {
  readonly model: string;
  readonly host: string | null;
  /** The connection of the host its sessions ran on; null for those that name none. */
  readonly connection: string | null;
  readonly totals: UsageTotals;
}

export interface TeammateUsage {
  /** Who started the shifts, by the name recorded then, on whichever computer; null for the shifts with none. */
  readonly teammate: string | null;
  readonly totals: UsageTotals;
}

/**
 * Which sessions a usage view counts: those that started from `from` up to, not including, `to`
 * (epoch seconds), on any of `models` (the model names the records spell), in any of `projects` (by
 * id), of the shifts any of `teammates` started. Left out, a bound or a list does not narrow anything.
 */
export interface UsageFilter {
  readonly from?: number;
  readonly to?: number;
  readonly models?: readonly string[];
  readonly projects?: readonly string[];
  readonly teammates?: readonly string[];
}

/** The query parameters that carry a usage filter; `model`, `project` and `teammate` repeat once per value. */
export const USAGE_QUERY = { from: "from", to: "to", model: "model", project: "project", teammate: "teammate" } as const;

/** Time and tokens added up from the session lines the records carry. */
export interface UsageOverview {
  readonly total: UsageTotals;
  readonly byProject: readonly ProjectUsage[];
  readonly byShift: readonly ShiftUsage[];
  readonly byModel: readonly ModelUsage[];
  readonly byTeammate: readonly TeammateUsage[];
  /** Every model, project and teammate the sessions in the period name, before those filters narrow them. */
  readonly models: readonly string[];
  readonly projects: readonly { readonly projectId: string; readonly name: string }[];
  readonly teammates: readonly string[];
}

/** What one completed item of a shift came to, kept once the shift's own records may be gone. A field the summary leaves out is null. */
export interface DeliveredItem {
  readonly number: number | null;
  readonly id: string | null;
  readonly title: string;
  readonly outcome: string | null;
  readonly verification: string | null;
  readonly limitations: string | null;
  readonly decisions: string | null;
  readonly references: string | null;
}

/** What a condensed shift delivered, item by item. */
export interface DeliverySummary {
  /** The shift's archive folder. */
  readonly folder: string;
  /** The summary's file, relative to the project. */
  readonly path: string;
  readonly title: string;
  readonly usage: string | null;
  /** The filed shift's id while its own records are still there; null once they are removed. */
  readonly records: string | null;
  /** How many items the shift completed, and how many of them have an outcome and a verification here. */
  readonly completed: number;
  readonly covered: number;
  /** The completed items not covered, as far as the records or the summary name them. */
  readonly missing: readonly string[];
  readonly items: readonly DeliveredItem[];
}

/** One filed shift, as its history-index entry records it. A missing field is null. */
export interface FiledShift {
  /** The filed shift's id while its own records are still there; null once only this entry is left. */
  readonly records: string | null;
  readonly folder: string;
  readonly title: string;
  readonly version: string | null;
  readonly objective: string | null;
  readonly contracts: string | null;
  readonly verification: string | null;
  readonly sources: string | null;
  readonly limits: string | null;
  readonly hostLine: string | null;
  readonly host: string | null;
  readonly shiftId: string | null;
  readonly workTarget: string | null;
  readonly branch: string | null;
  readonly base: string | null;
  readonly outcome: string | null;
  readonly evidence: string | null;
  readonly commits: string | null;
  readonly duration: string | null;
  readonly usage: string | null;
  readonly ending: string | null;
  readonly openItems: string | null;
  readonly earlier: string | null;
  readonly recordGaps: string | null;
}

export interface HistorySubject {
  readonly name: string;
  readonly text: string;
}

export interface ProjectHistory {
  readonly projectId: string;
  readonly name: string;
  /** The index file the entries come from, relative to the project; null when the project has none. */
  readonly indexPath: string | null;
  readonly entries: readonly FiledShift[];
  /** What each condensed shift delivered, the newest first. */
  readonly summaries: readonly DeliverySummary[];
  readonly condensed: string | null;
  readonly subjects: readonly HistorySubject[];
  readonly usage: UsageOverview;
}
