import type { StartSessionRequest } from "@contracts/chat";
import { SHIPPED_SKILL_SOURCE, SHIPPED_SKILLS, type SkillRef } from "@contracts/skills";
import { sameSkill } from "../skills/api";

/** How a conversation plans: in its agent's own plan mode or not, and with the skills the person chose for it. */
export interface Planning {
  readonly planMode: boolean;
  readonly skills: readonly SkillRef[];
}

/** A conversation the person chose nothing for. */
export const PLAIN_PLANNING: Planning = { planMode: false, skills: [] };

/** The skill Nightshift ships that works an idea out with the person before anything is planned. */
export const BRAINSTORM: SkillRef = { source: SHIPPED_SKILL_SOURCE, key: SHIPPED_SKILLS.brainstorm };

export const hasSkill = (skills: readonly SkillRef[], skill: SkillRef): boolean => skills.some((each) => sameSkill(each, skill));

/** `skills` with `skill` in it or out of it; one that is there already keeps its place. */
export const withSkill = (skills: readonly SkillRef[], skill: SkillRef, on: boolean): readonly SkillRef[] => {
  if (hasSkill(skills, skill) === on) return skills;
  return on ? [...skills, { source: skill.source, key: skill.key }] : skills.filter((each) => !sameSkill(each, skill));
};

/** The part of a new conversation's request that says how it plans; nothing is named that was not chosen. */
export const startsPlanning = ({ planMode, skills }: Planning): Pick<StartSessionRequest, "planMode" | "skills"> => ({
  ...(planMode ? { planMode } : {}),
  ...(skills.length === 0 ? {} : { skills }),
});
