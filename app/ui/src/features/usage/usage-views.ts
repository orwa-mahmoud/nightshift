import { placeOf } from "@shared/agents/use-host-name";
import type { ModelUsage, UsageTotals } from "@contracts/history";
import { modelColourOf, modelNameOf } from "@shared/models/models";

/** One row of a usage view: what it is, the colour it is drawn in, and its totals. */
export interface UsageEntry {
  readonly key: string;
  /** Null when the records never named it, such as a session with no model. */
  readonly name: string | null;
  readonly colour: string | null;
  /** Where it ran, each as `placeOf` writes it, for a model. */
  readonly hosts: readonly string[];
  readonly totals: UsageTotals;
  /** Where its records open, for a project or a shift that has a page. */
  readonly to?: string;
}

const addNullable = (left: number | null, right: number | null): number | null =>
  left === null && right === null ? null : (left ?? 0) + (right ?? 0);

/** All that went through the cache, read and written. */
export const cacheOf = ({ cacheRead, cacheWrite }: UsageTotals): number | null => addNullable(cacheRead, cacheWrite);

/** Two totals as one; a figure stays unrecorded only when neither side recorded it. */
const addTotals = (left: UsageTotals, right: UsageTotals): UsageTotals => ({
  workingSeconds: addNullable(left.workingSeconds, right.workingSeconds),
  pausedSeconds: addNullable(left.pausedSeconds, right.pausedSeconds),
  pauses: [...left.pauses, ...right.pauses],
  input: addNullable(left.input, right.input),
  cacheWrite: addNullable(left.cacheWrite, right.cacheWrite),
  cacheRead: addNullable(left.cacheRead, right.cacheRead),
  output: addNullable(left.output, right.output),
  reasoning: addNullable(left.reasoning, right.reasoning),
});

/** Longest working time first; a row with none last. */
export const byWorkingTime = (entries: readonly UsageEntry[]): readonly UsageEntry[] =>
  entries.toSorted((left, right) => (right.totals.workingSeconds ?? -1) - (left.totals.workingSeconds ?? -1));

/** Usage by model as a person names models: every spelling of one model is one row, and each account it ran on has its own. */
export const modelEntries = (models: readonly ModelUsage[]): readonly UsageEntry[] => {
  const grouped = new Map<string, { name: string | null; colour: string | null; hosts: Set<string>; totals: UsageTotals }>();
  for (const usage of models) {
    const name = modelNameOf(usage.model);
    // An account has its own row, so that what each one used stands apart.
    const key = placeOf({ host: name ?? "", connection: usage.connection });
    const place = usage.host === null ? null : placeOf({ host: usage.host, connection: usage.connection });
    const seen = grouped.get(key);
    if (seen === undefined) {
      grouped.set(key, { name, colour: name === null ? null : modelColourOf(usage.model), hosts: new Set(place === null ? [] : [place]), totals: usage.totals });
    } else {
      if (place !== null) seen.hosts.add(place);
      seen.totals = addTotals(seen.totals, usage.totals);
    }
  }
  return byWorkingTime([...grouped].map(([key, entry]) => ({ key, name: entry.name, colour: entry.colour, hosts: [...entry.hosts], totals: entry.totals })));
};
