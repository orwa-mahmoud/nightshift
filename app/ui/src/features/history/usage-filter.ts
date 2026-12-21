import { USAGE_QUERY, type UsageFilter } from "@contracts/history";
import { modelNameOf } from "@shared/models/models";
import { SECOND_MS } from "@core/time";

/** The periods a person picks usage by; `custom` takes its own first and last day. */
export const PERIODS = { all: "all", today: "today", week: "week", month: "month", custom: "custom" } as const;
export type Period = (typeof PERIODS)[keyof typeof PERIODS];

/** How many days, today included, each rolling period covers. */
const PERIOD_DAYS = { [PERIODS.today]: 1, [PERIODS.week]: 7, [PERIODS.month]: 30 } as const;

/** A day as the date input spells it: `YYYY-MM-DD`. */
const DAY = /^(\d{4})-(\d{2})-(\d{2})$/;

const epochSeconds = (date: Date): number => Math.floor(date.getTime() / SECOND_MS);

/** Midnight at the start of a local day, `offset` days after `day`. */
const startOfDay = (day: Date, offset = 0): Date => new Date(day.getFullYear(), day.getMonth(), day.getDate() + offset);

/** The local day a `YYYY-MM-DD` value names, or undefined for anything else. */
export const parseDay = (value: string | null | undefined): Date | undefined => {
  const match = DAY.exec(value ?? "");
  if (match === null) return undefined;
  const [, year, month, day] = match.map(Number);
  if (year === undefined || month === undefined || day === undefined) return undefined;
  const date = new Date(year, month - 1, day);
  return date.getMonth() === month - 1 && date.getDate() === day ? date : undefined;
};

/** A local day as `YYYY-MM-DD`. */
export const dayValue = (date: Date): string =>
  `${String(date.getFullYear())}-${String(date.getMonth() + 1).padStart(2, "0")}-${String(date.getDate()).padStart(2, "0")}`;

/** The first and last day a custom range starts on: the last 30 days, today included. */
export const defaultRange = (now: Date): { from: string; to: string } => ({
  from: dayValue(startOfDay(now, 1 - PERIOD_DAYS[PERIODS.month])),
  to: dayValue(now),
});

/**
 * The period as the server reads it, in local days: from midnight at its first day up to midnight
 * after its last. A custom range with a missing or reversed day counts nothing until it is fixed.
 */
export const periodBounds = (period: Period, now: Date, custom: { from?: string | null; to?: string | null } = {}): Pick<UsageFilter, "from" | "to"> | undefined => {
  if (period === PERIODS.all) return {};
  if (period === PERIODS.custom) {
    const first = parseDay(custom.from);
    const last = parseDay(custom.to);
    if (first === undefined || last === undefined || first > last) return undefined;
    return { from: epochSeconds(first), to: epochSeconds(startOfDay(last, 1)) };
  }
  return { from: epochSeconds(startOfDay(now, 1 - PERIOD_DAYS[period])), to: epochSeconds(startOfDay(now, 1)) };
};

/** One model as a person picks it, and every spelling the records use for it. */
export interface ModelChoice {
  readonly name: string;
  readonly models: readonly string[];
}

/** The models to pick from, one per name, in name order; a session with no model is not a choice. */
export const modelChoices = (models: readonly string[]): readonly ModelChoice[] => {
  const grouped = new Map<string, string[]>();
  for (const model of models) {
    const name = modelNameOf(model);
    if (name === null) continue;
    grouped.set(name, [...(grouped.get(name) ?? []), model]);
  }
  return [...grouped].map(([name, spellings]) => ({ name, models: spellings })).sort((left, right) => left.name.localeCompare(right.name));
};

/** The usage address's query for a filter; empty when it narrows nothing. */
export const usageQuery = (filter: UsageFilter): string => {
  const params = new URLSearchParams();
  if (filter.from !== undefined) params.set(USAGE_QUERY.from, String(filter.from));
  if (filter.to !== undefined) params.set(USAGE_QUERY.to, String(filter.to));
  for (const model of filter.models ?? []) params.append(USAGE_QUERY.model, model);
  for (const project of filter.projects ?? []) params.append(USAGE_QUERY.project, project);
  for (const teammate of filter.teammates ?? []) params.append(USAGE_QUERY.teammate, teammate);
  const query = params.toString();
  return query === "" ? "" : `?${query}`;
};
