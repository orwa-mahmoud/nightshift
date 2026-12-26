import { PROFILE_CHECKS, PROFILE_KEPT, PROFILE_PERMISSIONS, PROFILE_PICKS } from "@contracts/catalogs";
import { NAMESPACES } from "@core/constants";
import { useTranslation } from "react-i18next";
import { type FactName, useFactWords } from "./words";

/** The problems an entry's check names, by the words it opens with, up to a colon. */
const KNOWN = {
  "H1 must name the ending": "ending",
  "no pasteable item": "item",
  "add a Verify": "verify",
  "invalid match": "match",
  "missing match": "matchMissing",
  "duplicate match": "matchTwice",
  "invalid color": "color",
  "duplicate color": "colorTwice",
  "missing key": "checkMissing",
  "unknown key": "checkUnknown",
  "duplicate key": "checkTwice",
  "invalid min": "min",
  "invalid type": "type",
  "unclosed fence": "fence",
  "add content beyond headings and catalog metadata": "body",
} as const;
const isKnown = (words: string): words is keyof typeof KNOWN => Object.hasOwn(KNOWN, words);

/** The words that open each line of a profile, by the fact the line holds. */
const PROFILE_LINES: Readonly<Record<(typeof PROFILE_PICKS)[number]["fact"] | typeof PROFILE_CHECKS | (typeof PROFILE_KEPT)[number] | (typeof PROFILE_PERMISSIONS)[number], string>> = {
  planItem: "Plan item",
  planContract: "Plan contract",
  receipt: "Receipt",
  morningReport: "Morning report",
  gates: "Checks",
  checks: "Checks run",
  forbiddenCommands: "Commands it may not run",
  neverCommitPatterns: "Text it may not commit",
  protectedDirs: "Folders Git never touches",
  sudo: "Sudo",
  containers: "Containers",
  "global-packages": "Global packages",
  daemons: "Daemons",
  "external-services": "External services",
};
const PROFILE_FACTS: readonly (keyof typeof PROFILE_LINES)[] = [...PROFILE_PICKS.map((pick) => pick.fact), PROFILE_CHECKS, ...PROFILE_KEPT, ...PROFILE_PERMISSIONS];

/** What the check of a profile says about one of its lines. */
const PROFILE_PROBLEMS = [
  { of: "lineTwice", said: /^duplicate (.+) line$/ },
  { of: "lineEmpty", said: /^(.+) (?:names no entry|names nothing)$/ },
  { of: "cadence", said: /^(.+) must be never, / },
  { of: "permission", said: /^(.+) must be allow, deny or project$/ },
] as const;

const profileProblem = (said: string): { readonly of: (typeof PROFILE_PROBLEMS)[number]["of"]; readonly fact: FactName } | null => {
  for (const problem of PROFILE_PROBLEMS) {
    const line = problem.said.exec(said)?.[1];
    const fact = PROFILE_FACTS.find((name) => PROFILE_LINES[name] === line);
    if (fact !== undefined) return { of: problem.of, fact };
  }
  return null;
};

/** What an entry gets wrong, in the person's words; a problem the app has no words for shows as the check says it. */
export const useProblemWords = () => {
  const { t } = useTranslation(NAMESPACES.catalogs);
  const words = useFactWords();
  return (said: string): string => {
    const opening = said.split(":", 1)[0] ?? said;
    if (isKnown(opening)) return t(`problems.known.${KNOWN[opening]}`);
    const line = profileProblem(said);
    return line === null ? said : t(`problems.known.${line.of}`, { fact: words.name(line.fact) });
  };
};
