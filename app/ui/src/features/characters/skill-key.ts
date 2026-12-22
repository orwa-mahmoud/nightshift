import type { SkillSummary } from "@contracts/skills";
import { PERSONAL_SKILL_SOURCE, SKILL_KEY_MAX, SKILL_KEY_PATTERN } from "@contracts/skills";

/** The short names of the person's own skills. */
export const ownKeys = (skills: readonly SkillSummary[]): ReadonlySet<string> => new Set(skills.filter((skill) => skill.source === PERSONAL_SKILL_SOURCE).map((skill) => skill.key));

/** Why `key` cannot name a new skill of the person's own, as the words that say it are called; null when it can. */
export const keyProblem = (key: string, skills: readonly SkillSummary[]): "keyNeeded" | "keyTaken" | null => {
  if (!SKILL_KEY_PATTERN.test(key) || key.length > SKILL_KEY_MAX) return "keyNeeded";
  return ownKeys(skills).has(key) ? "keyTaken" : null;
};
