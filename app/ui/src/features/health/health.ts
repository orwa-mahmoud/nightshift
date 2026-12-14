import type { HealthFinding, HealthLevel, ProjectHealth } from "@contracts/health";
import { HEALTH_AREAS, HEALTH_LEVELS } from "@contracts/health";
import { projectIdField } from "@shared/catalog/arguments";

/** A finding with the run its report is about. */
export interface PlacedFinding {
  readonly run: string | null;
  readonly finding: HealthFinding;
}

/** The order the levels are shown in: what is broken first. */
const LEVEL_ORDER: readonly HealthLevel[] = [HEALTH_LEVELS.broken, HEALTH_LEVELS.attention, HEALTH_LEVELS.works];

/** Every finding of a project, with its run, the broken ones first and what works last, each level in Doctor's own order. */
export const findingsOf = (health: ProjectHealth): readonly PlacedFinding[] => {
  const all = health.reports.flatMap((report) => report.findings.map((finding) => ({ run: report.run, finding })));
  // A finding about the computer, such as a host's hooks, is the same in every run's report: it is shown once.
  const seen = new Set<string>();
  const once = all.filter(({ finding }) => {
    if (finding.area !== HEALTH_AREAS.hooks) return true;
    const key = `${finding.level} ${finding.text}`;
    if (seen.has(key)) return false;
    seen.add(key);
    return true;
  });
  return LEVEL_ORDER.flatMap((level) => once.filter(({ finding }) => finding.level === level));
};

/** How many findings a project has at each level. */
export const countsOf = (health: ProjectHealth): Readonly<Record<HealthLevel, number>> => {
  const counts = { [HEALTH_LEVELS.works]: 0, [HEALTH_LEVELS.attention]: 0, [HEALTH_LEVELS.broken]: 0 };
  for (const { finding } of findingsOf(health)) counts[finding.level] += 1;
  return counts;
};

/** The worst level among a project's findings; what works when it has none. */
export const worstOf = (health: ProjectHealth): HealthLevel => {
  const counts = countsOf(health);
  if (counts.broken > 0) return HEALTH_LEVELS.broken;
  return counts.attention > 0 ? HEALTH_LEVELS.attention : HEALTH_LEVELS.works;
};


/** A single quote inside a single-quoted shell word: close the quote, an escaped quote, open it again. */
const QUOTED_QUOTE = String.raw`'\''`;

/** The command a finding's fix is, as a person would type it. */
export const commandOf = (fix: readonly string[]): string => ["ns", ...fix.map((word) => (/^[\w./:@-]+$/.test(word) ? word : `'${word.replaceAll("'", QUOTED_QUOTE)}'`))].join(" ");

/** The colour each health level shows in. */
export const LEVEL_COLOURS = { [HEALTH_LEVELS.works]: "teal", [HEALTH_LEVELS.attention]: "yellow", [HEALTH_LEVELS.broken]: "red" } as const;

/** The arguments of an action that names the open project and nothing else. */
export const projectArguments = (projectId: string) => ({ type: "object" as const, properties: { projectId: projectIdField(projectId) }, required: ["projectId"], additionalProperties: false as const });
