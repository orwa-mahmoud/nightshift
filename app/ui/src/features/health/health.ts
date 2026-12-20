import type { HealthFinding, HealthLevel, ProjectHealth } from "@contracts/health";
import { HEALTH_AREAS, HEALTH_LEVELS } from "@contracts/health";
import { projectIdField } from "@shared/catalog/arguments";

/** A finding with the shift its report is about. */
export interface PlacedFinding {
  readonly shift: string | null;
  readonly finding: HealthFinding;
}

/** The order the levels are shown in: what is broken first. */
const LEVEL_ORDER: readonly HealthLevel[] = [HEALTH_LEVELS.broken, HEALTH_LEVELS.attention, HEALTH_LEVELS.works];

/** Whether a finding is about the computer, such as an agent's hooks or its version of Nightshift, rather than the project. */
const aboutComputer = (finding: HealthFinding): boolean => finding.area === HEALTH_AREAS.hooks || finding.area === HEALTH_AREAS.versions;

/** Whether every shift's report repeats a finding that is about none of them. */
const ofNoShift = (finding: HealthFinding): boolean => aboutComputer(finding) || finding.choices.length > 0;

/**
 * Every finding of a project, with its shift, the broken ones first and what works last, each level in Doctor's own order.
 * A finding about the computer, or one the person has to settle for the project, is the same in every shift's report: it is shown once, with no shift.
 */
export const findingsOf = (health: ProjectHealth): readonly PlacedFinding[] => {
  const all = health.reports.flatMap((report) => report.findings.map((finding) => ({ shift: ofNoShift(finding) ? null : report.shift, finding })));
  const seen = new Set<string>();
  const once = all.filter(({ finding }) => {
    if (!ofNoShift(finding)) return true;
    const key = `${finding.level} ${finding.text}`;
    if (seen.has(key)) return false;
    seen.add(key);
    return true;
  });
  return LEVEL_ORDER.flatMap((level) => once.filter(({ finding }) => finding.level === level));
};

/**
 * The findings about the computer, which every project's report repeats, split from each project's
 * own: the page shows them once, as one report of the first project read, so a fix runs there.
 */
export const splitComputer = (projects: readonly ProjectHealth[]): { readonly computer: ProjectHealth | null; readonly projects: readonly ProjectHealth[] } => {
  const own = projects.map((health) => ({ ...health, reports: health.reports.map((report) => ({ ...report, findings: report.findings.filter((finding) => !aboutComputer(finding)) })) }));
  const first = projects.find((health) => health.reports.some((report) => report.findings.some(aboutComputer)));
  if (first === undefined) return { computer: null, projects: own };
  const findings = projects.flatMap((health) => health.reports.flatMap((report) => report.findings.filter(aboutComputer)));
  return { computer: { ...first, reports: [{ shift: null, findings }] }, projects: own };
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
