import type { SkillRef } from "@contracts/skills";

/** What a profile writes for a question of the plan room that is answered with nothing. */
const NONE = "none";

/** The ways a plan can be brainstormed, in the order the profile writes them. */
export const WAYS_TO_BRAINSTORM = ["edge-cases", "pre-mortem", "ordering", "research"] as const;
export type WayToBrainstorm = (typeof WAYS_TO_BRAINSTORM)[number];

/** The ways `said` names: empty for none of them, null while the profile does not answer. */
export const brainstormOf = (said: string): readonly WayToBrainstorm[] | null => {
  if (said === "") return null;
  const named = new Set(said.split(",").map((word) => word.trim()));
  return WAYS_TO_BRAINSTORM.filter((way) => named.has(way));
};
export const brainstormWords = (ways: readonly string[]): string => (ways.length === 0 ? NONE : WAYS_TO_BRAINSTORM.filter((way) => ways.includes(way)).join(", "));

/** Whether each item gets lines that say what shows its work, and what a missing file does. */
export const EVIDENCE_ANSWERS = { none: "none", lines: "lines" } as const;
export type EvidenceAnswer = keyof typeof EVIDENCE_ANSWERS;
export const EVIDENCE_CHECKS = ["off", "report", "block"] as const;
export type EvidenceCheck = (typeof EVIDENCE_CHECKS)[number];
const CHECK = "check ";

export interface EvidenceSaid {
  readonly answer: EvidenceAnswer;
  /** What a missing file does; null when that is the project's to say. */
  readonly check: EvidenceCheck | null;
}
export const evidenceOf = (said: string): EvidenceSaid | null => {
  if (said === "") return null;
  if (said === NONE) return { answer: EVIDENCE_ANSWERS.none, check: null };
  const check = said.split(CHECK)[1]?.trim();
  return { answer: EVIDENCE_ANSWERS.lines, check: EVIDENCE_CHECKS.find((each) => each === check) ?? null };
};
export const evidenceWords = ({ answer, check }: EvidenceSaid): string => {
  if (answer === EVIDENCE_ANSWERS.none) return NONE;
  return check === null ? EVIDENCE_ANSWERS.lines : `${EVIDENCE_ANSWERS.lines}, ${CHECK}${check}`;
};

/** Whether each item is reviewed before it is ticked, and whether that waits for its evidence. */
export const REVIEW_ANSWERS = { none: NONE, after: "after evidence", without: "without evidence" } as const;
export type ReviewAnswer = keyof typeof REVIEW_ANSWERS;
export const REVIEW_KEYS = ["none", "after", "without"] as const satisfies readonly ReviewAnswer[];

export interface ReviewSaid {
  readonly answer: ReviewAnswer;
  /** The agent that reviews, in the profile's words; null when it names none. */
  readonly who: string | null;
}
export const reviewOf = (said: string): ReviewSaid | null => {
  const [timing = "", who = ""] = said.split(/,(.*)/s).map((part) => part.trim());
  const answer = REVIEW_KEYS.find((key) => timing === REVIEW_ANSWERS[key]);
  return answer === undefined ? null : { answer, who: who === "" ? null : who };
};
export const reviewWords = ({ answer, who }: ReviewSaid): string => (answer === "none" || who === null ? REVIEW_ANSWERS[answer] : `${REVIEW_ANSWERS[answer]}, ${who}`);

/** The skills a profile names, each as `with SOURCE/KEY`, in quotes where the name holds a space. */
const SKILL = /\bwith (?:"((?:[^"\\]|\\.)*)"|(\S+))/g;
export const skillsOf = (said: string): readonly SkillRef[] =>
  [...said.matchAll(SKILL)].flatMap(([, quoted, plain]) => {
    const name = quoted === undefined ? (plain ?? "") : (JSON.parse(`"${quoted}"`) as string);
    const at = name.indexOf("/");
    return at < 1 ? [] : [{ source: name.slice(0, at), key: name.slice(at + 1) }];
  });
export const skillsWords = (skills: readonly SkillRef[]): string =>
  skills.map(({ source, key }) => `${source}/${key}`).map((name) => `with ${/[\s"]/.test(name) ? JSON.stringify(name) : name}`).join(" ");
