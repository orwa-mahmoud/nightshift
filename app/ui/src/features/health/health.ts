import type { HealthFinding, HealthLevel, ProjectHealth } from "@contracts/health";
import { HEALTH_AREAS, HEALTH_LEVELS, HEALTH_STATES } from "@contracts/health";

/** A finding with the shifts it is about: none when it is about the project or the computer. */
export interface PlacedFinding {
  readonly shifts: readonly string[];
  readonly finding: HealthFinding;
}

/** The order the levels are shown in: what is broken first. */
export const LEVEL_ORDER: readonly HealthLevel[] = [HEALTH_LEVELS.broken, HEALTH_LEVELS.attention, HEALTH_LEVELS.works];

/** Whether a finding is about the computer, such as an agent's hooks or its version of Nightshift, rather than the project. */
const aboutComputer = (finding: HealthFinding): boolean => finding.area === HEALTH_AREAS.hooks || finding.area === HEALTH_AREAS.versions;

/** The command that changes how the project's records are kept: a window says what changes, and asks first. */
const MIGRATE_VERB = "migrate-state";

/** Whether a finding offers to change how the project's records are kept. */
export const offersMigration = ({ fix }: HealthFinding): boolean => fix?.[0] === MIGRATE_VERB;

/** Whether every shift's report repeats a finding that is about none of them. */
const ofNoShift = (finding: HealthFinding): boolean => aboutComputer(finding) || finding.area === HEALTH_AREAS.templates || offersMigration(finding) || finding.choices.length > 0;

/** What makes two findings the same: how grave, what was found, and what would put it right. */
const sameAs = ({ level, area, text, words, fix, choices }: HealthFinding): string => JSON.stringify([level, area, text, words, fix, choices]);

/**
 * Every finding of a project once, with the shifts it is about, the broken ones first and what works last, each level in Doctor's own order.
 * One that is about the computer, a template of the project, how its records are kept, a choice the person has to make for the project, or that every one of several shifts reports, names no shift.
 */
export const findingsOf = (health: ProjectHealth): readonly PlacedFinding[] => {
  const found = new Map<string, { readonly finding: HealthFinding; readonly shifts: Set<string> }>();
  for (const { shift, findings } of health.reports) {
    for (const finding of findings) {
      const key = sameAs(finding);
      const held = found.get(key) ?? { finding, shifts: new Set<string>() };
      if (shift !== null) held.shifts.add(shift);
      found.set(key, held);
    }
  }
  const isOfAll = (shifts: ReadonlySet<string>): boolean => shifts.size > 1 && shifts.size === health.reports.length;
  const once = [...found.values()].map(({ finding, shifts }) => ({ finding, shifts: ofNoShift(finding) || isOfAll(shifts) ? [] : [...shifts] }));
  return LEVEL_ORDER.flatMap((level) => once.filter(({ finding }) => finding.level === level));
};

const keeping = (health: ProjectHealth, keep: (finding: HealthFinding) => boolean): ProjectHealth => ({ ...health, reports: health.reports.map((report) => ({ ...report, findings: report.findings.filter(keep) })) });

/** A project's report without what is about the computer, which the main Health page says once, for every project. */
export const ownFindings = (health: ProjectHealth): ProjectHealth => keeping(health, (finding) => !aboutComputer(finding));

/** The rest of a project's report: what is about the computer, and the same in every project. */
export const computerFindings = (health: ProjectHealth): ProjectHealth => keeping(health, aboutComputer);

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

/** How many of a project's findings ask for something. */
export const problemsIn = (health: ProjectHealth): number => {
  const counts = countsOf(health);
  return counts.broken + counts.attention;
};

/** The projects with the most to put right first: those that could not be read, then by what is broken and what needs attention, then by name. */
export const troubledFirst = (projects: readonly ProjectHealth[]): readonly ProjectHealth[] => {
  const weight = (health: ProjectHealth): readonly number[] => [health.state === HEALTH_STATES.failed ? 1 : 0, countsOf(health).broken, countsOf(health).attention];
  return projects.toSorted((left, right) => {
    const other = weight(right);
    const difference = weight(left).map((mine, at) => (other[at] ?? 0) - mine).find((each) => each !== 0);
    return difference ?? left.name.localeCompare(right.name);
  });
};

/** A single quote inside a single-quoted shell word: close the quote, an escaped quote, open it again. */
const QUOTED_QUOTE = String.raw`'\''`;

/** The command a finding's fix is, as a person would type it. */
export const commandOf = (fix: readonly string[]): string => ["ns", ...fix.map((word) => (/^[\w./:@-]+$/.test(word) ? word : `'${word.replaceAll("'", QUOTED_QUOTE)}'`))].join(" ");

/** The colour each health level shows in. */
export const LEVEL_COLOURS = { [HEALTH_LEVELS.works]: "teal", [HEALTH_LEVELS.attention]: "yellow", [HEALTH_LEVELS.broken]: "red" } as const;
