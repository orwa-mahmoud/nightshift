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

export interface RunUsage {
  readonly projectId: string;
  readonly run: string;
  readonly filed: boolean;
  readonly teammate: string | null;
  readonly totals: UsageTotals;
}

export interface ModelUsage {
  readonly model: string;
  readonly host: string | null;
  readonly totals: UsageTotals;
}

export interface TeammateUsage {
  readonly teammate: string | null;
  readonly totals: UsageTotals;
}

/** Time and tokens added up from the session lines the records carry. */
export interface UsageOverview {
  readonly total: UsageTotals;
  readonly byProject: readonly ProjectUsage[];
  readonly byRun: readonly RunUsage[];
  readonly byModel: readonly ModelUsage[];
  readonly byTeammate: readonly TeammateUsage[];
}

/** One filed shift, as its history-index entry records it. A missing field is null. */
export interface FiledShift {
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
  readonly entries: readonly FiledShift[];
  readonly condensed: string | null;
  readonly subjects: readonly HistorySubject[];
  readonly usage: UsageOverview;
}

export const EMPTY_USAGE: UsageTotals = Object.freeze({
  workingSeconds: null,
  pausedSeconds: null,
  pauses: Object.freeze([]),
  input: null,
  cacheWrite: null,
  cacheRead: null,
  output: null,
  reasoning: null,
});
