import type { SkillRef, SkillSource, SkillsResponse } from "@contracts/skills";
import { SKILL_SOURCE_KINDS } from "@contracts/skills";
import { NAMESPACES } from "@core/constants";
import { useTranslation } from "react-i18next";
import { sameSkill } from "./api";

/** A source's name as the person reads it: their own skills by that name, a library by the one they gave it. */
export const useSourceName = (): ((source: SkillSource | undefined, id: string) => string) => {
  const { t } = useTranslation(NAMESPACES.characters);
  return (source, id) => {
    if (source === undefined) return id;
    return source.kind === SKILL_SOURCE_KINDS.personal ? t("skills.yourOwn") : source.name;
  };
};

/** A skill as a picker's value, and back. */
export const skillValueOf = (skill: SkillRef): string => JSON.stringify([skill.source, skill.key]);
export const skillOfValue = (value: string): SkillRef => {
  const [source, key] = JSON.parse(value) as [string, string];
  return { source, key };
};

/** Every skill a source offers that is not among `had`, for a picker, under its source's name. */
export const useSkillGroups = (listing: SkillsResponse | undefined, had: readonly SkillRef[]): { group: string; items: { value: string; label: string }[] }[] => {
  const sourceName = useSourceName();
  const offered = (listing?.skills ?? []).filter((candidate) => !had.some((skill) => sameSkill(skill, candidate)));
  return (listing?.sources ?? [])
    .map((source) => ({
      group: sourceName(source, source.id),
      items: offered.filter((candidate) => candidate.source === source.id).map((candidate) => ({ value: skillValueOf(candidate), label: `${candidate.key} — ${candidate.description}` })),
    }))
    .filter((group) => group.items.length > 0);
};
