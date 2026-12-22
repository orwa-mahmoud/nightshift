import type { SkillRef, SkillSource, SkillsResponse, SkillSummary } from "@contracts/skills";
import { SKILL_SOURCE_KINDS } from "@contracts/skills";
import { NAMESPACES } from "@core/constants";
import { useTranslation } from "react-i18next";
import type { Choice } from "../ui/choices";
import { sameSkill } from "./api";

/** A source's name as the person reads it: their own skills by that name, a library by the one they gave it. */
export const useSourceName = (): ((source: SkillSource | undefined) => string) => {
  const { t } = useTranslation(NAMESPACES.characters);
  return (source) => {
    if (source === undefined) return t("skills.removedLibrary");
    return source.kind === SKILL_SOURCE_KINDS.personal ? t("skills.yourOwn") : source.name;
  };
};

/** A skill as a picker's value, and back. */
export const skillValueOf = (skill: SkillRef): string => JSON.stringify([skill.source, skill.key]);
export const skillOfValue = (value: string): SkillRef => {
  const [source, key] = JSON.parse(value) as [string, string];
  return { source, key };
};

/** A skill as a picker names it: its key, and what it is for. */
const skillLabel = ({ key, description }: SkillSummary): string => `${key} — ${description}`;

/** Every skill a source offers that is not among `had`, for a picker, under its source's name. */
export const useSkillGroups = (listing: SkillsResponse | undefined, had: readonly SkillRef[]): { group: string; items: { value: string; label: string }[] }[] => {
  const sourceName = useSourceName();
  const offered = (listing?.skills ?? []).filter((candidate) => !had.some((skill) => sameSkill(skill, candidate)));
  return (listing?.sources ?? [])
    .map((source) => ({
      group: sourceName(source),
      items: offered.filter((candidate) => candidate.source === source.id).map((candidate) => ({ value: skillValueOf(candidate), label: skillLabel(candidate) })),
    }))
    .filter((group) => group.items.length > 0);
};

/** Every skill by its key alone, for a picker, under its source's name. A key two sources share is offered once: the person's own first, then the library added first, as an agent is given it. */
export const useSkillKeyGroups = (listing: SkillsResponse | undefined): { group: string; items: Choice[] }[] => {
  const sourceName = useSourceName();
  const skills = listing?.skills ?? [];
  const offered = skills.filter((skill, at) => skills.findIndex((other) => other.key === skill.key) === at);
  return (listing?.sources ?? [])
    .map((source) => ({ group: sourceName(source), items: offered.filter((skill) => skill.source === source.id).map((skill) => ({ value: skill.key, label: skillLabel(skill) })) }))
    .filter((group) => group.items.length > 0);
};
