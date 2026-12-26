import type { FoundSkillsResponse, SkillChange, SkillCustomization, SkillDraft, SkillImport, SkillImportResponse, SkillLibraryDraft, SkillRef, SkillResponse, SkillsResponse } from "@contracts/skills";
import { FOUND_SKILLS_FOLDER_PARAM, SKILL_PATHS } from "@contracts/skills";
import { QUERY_KEYS } from "@core/constants";
import { type QueryClient, useQuery } from "@tanstack/react-query";
import { getJson, sendJson } from "../api/client";
import { takeAnswer } from "../api/take-answer";

/** Every source, the skills each offers and the packages that cannot be offered, as they are on disk now. */
export const useSkills = () => useQuery({ queryKey: QUERY_KEYS.skills, queryFn: ({ signal }) => getJson<SkillsResponse>(SKILL_PATHS.skills, signal) });

/** One skill with its instructions, read only once asked for. */
export const useSkill = (skill: SkillRef | null) =>
  useQuery({
    queryKey: QUERY_KEYS.skill(skill?.source ?? "", skill?.key ?? ""),
    queryFn: ({ signal }) => getJson<SkillResponse>(SKILL_PATHS.skill(skill?.source ?? "", skill?.key ?? ""), signal),
    enabled: skill !== null,
  });

/** The skills there are to import: in the agents' own folders, or in the one named. Looked for only once asked. */
export const useFoundSkills = (folder: string | null, enabled: boolean) =>
  useQuery({
    queryKey: QUERY_KEYS.foundSkills(folder),
    queryFn: ({ signal }) => getJson<FoundSkillsResponse>(folder === null ? SKILL_PATHS.found : `${SKILL_PATHS.found}?${FOUND_SKILLS_FOLDER_PARAM}=${encodeURIComponent(folder)}`, signal),
    enabled,
  });

/** Copies a skill from elsewhere as one of the person's own; where it came from is only read. */
export const importSkill = (request: SkillImport) => sendJson<SkillImportResponse>(SKILL_PATHS.import, "POST", request);

export const createSkill = (draft: SkillDraft) => sendJson<SkillResponse>(SKILL_PATHS.skills, "POST", draft);

export const changeSkill = (skill: SkillRef, change: SkillChange) => sendJson<SkillResponse>(SKILL_PATHS.skill(skill.source, skill.key), "PATCH", change);

export const customizeSkill = (customization: SkillCustomization) => sendJson<SkillResponse>(SKILL_PATHS.customize, "POST", customization);

export const addSkillLibrary = (draft: SkillLibraryDraft) => sendJson<SkillsResponse>(SKILL_PATHS.libraries, "POST", draft);

export const removeSkillLibrary = (id: string) => sendJson<SkillsResponse>(SKILL_PATHS.library(id), "DELETE");

/** After a skill or a library changes: the listing is taken from the answer when it carries it, and every skill is read again. */
export const refreshSkills = async (queryClient: QueryClient, after?: SkillsResponse): Promise<void> => {
  if (after !== undefined) takeAnswer(queryClient, QUERY_KEYS.skills, after);
  await queryClient.invalidateQueries({ queryKey: QUERY_KEYS.skills });
};

/** Two references to the same skill. */
export const sameSkill = (left: SkillRef, right: SkillRef): boolean => left.source === right.source && left.key === right.key;

/** `skills` with `skill` at their end; one that is there already keeps its place. */
export const withSkill = (skills: readonly SkillRef[], { source, key }: SkillRef): readonly SkillRef[] =>
  skills.some((each) => sameSkill(each, { source, key })) ? skills : [...skills, { source, key }];
