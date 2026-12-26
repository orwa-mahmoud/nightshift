import type { SkillsResponse } from "@contracts/skills";
import { PERSONAL_SKILL_SOURCE, SKILL_SOURCE_KINDS } from "@contracts/skills";
import { ACTION_KINDS, NO_ARGUMENTS } from "@contracts/catalog";
import { enumOf, requiredTextArgument } from "@shared/catalog/arguments";
import { useAction } from "@shared/catalog/context";
import { addSkillLibrary, changeSkill, createSkill, customizeSkill, importSkill, refreshSkills, removeSkillLibrary } from "@shared/skills/api";
import { useQueryClient } from "@tanstack/react-query";

const KEY_FIELD = { type: "string", description: "Lowercase letters and digits, words joined by single hyphens." } as const;

/** The skills' actions for the assistant, the same changes the page's own controls make. */
export const useSkillActions = (listing: SkillsResponse | undefined): void => {
  const queryClient = useQueryClient();
  const known = listing !== undefined;
  const own = (listing?.skills ?? []).filter((skill) => skill.source === PERSONAL_SKILL_SOURCE).map((skill) => skill.key);
  const sources = (listing?.sources ?? []).map((source) => source.id);
  const libraries = (listing?.sources ?? []).filter((source) => source.kind === SKILL_SOURCE_KINDS.library).map((source) => source.id);
  const after = async <T,>(change: Promise<T>): Promise<T> => {
    const result = await change;
    await refreshSkills(queryClient);
    return result;
  };
  const optionalText = (args: Readonly<Record<string, unknown>>, name: string): string | undefined => {
    const value = args[name];
    if (value === undefined) return undefined;
    if (typeof value !== "string") throw new Error(`${name} must be text`);
    return value;
  };

  useAction(
    () => ({
      descriptor: {
        key: "skill.create",
        kind: ACTION_KINDS.write,
        description: "Make a skill of the person's own: a key that never changes, a one-line description of what it is for, and its instructions.",
        arguments: NO_ARGUMENTS,
        jsonSchema: {
          type: "object",
          properties: { key: KEY_FIELD, description: { type: "string" }, instructions: { type: "string" } },
          required: ["key", "description", "instructions"],
          additionalProperties: false,
        },
      },
      isAvailable: () => known,
      run: (args) => after(createSkill({ key: requiredTextArgument(args, "key"), description: requiredTextArgument(args, "description"), instructions: optionalText(args, "instructions") ?? "" })),
    }),
    [known],
  );

  useAction(
    () => ({
      descriptor: {
        key: "skill.change",
        kind: ACTION_KINDS.write,
        description: "Change the description or the instructions of a skill of the person's own. A library's skill is never changed; customize it instead.",
        arguments: NO_ARGUMENTS,
        jsonSchema: {
          type: "object",
          properties: { key: { type: "string", enum: enumOf(own) }, description: { type: "string" }, instructions: { type: "string" } },
          required: ["key"],
          additionalProperties: false,
        },
      },
      isAvailable: () => own.length > 0,
      run: (args) => {
        const description = optionalText(args, "description");
        const instructions = optionalText(args, "instructions");
        return after(changeSkill({ source: PERSONAL_SKILL_SOURCE, key: requiredTextArgument(args, "key") }, { ...(description === undefined ? {} : { description }), ...(instructions === undefined ? {} : { instructions }) }));
      },
    }),
    [own.join("|")],
  );

  useAction(
    () => ({
      descriptor: {
        key: "skill.customize",
        kind: ACTION_KINDS.write,
        description: "Copy a skill, every file of it, as one of the person's own under a new key. The skill's library is left as it is, and no character changes.",
        arguments: NO_ARGUMENTS,
        jsonSchema: {
          type: "object",
          properties: { source: { type: "string", enum: enumOf(sources) }, key: { type: "string" }, as: KEY_FIELD },
          required: ["source", "key", "as"],
          additionalProperties: false,
        },
      },
      isAvailable: () => known,
      run: (args) => after(customizeSkill({ source: requiredTextArgument(args, "source"), key: requiredTextArgument(args, "key"), as: requiredTextArgument(args, "as") })),
    }),
    [known, sources.join("|")],
  );

  useAction(
    () => ({
      descriptor: {
        key: "skill.import",
        kind: ACTION_KINDS.write,
        description: "Copy a skill from a folder on this computer, the one that holds its SKILL.md, as one of the person's own. The folder is left as it is and nothing in it is run.",
        arguments: NO_ARGUMENTS,
        jsonSchema: {
          type: "object",
          properties: { folder: { type: "string", description: "The skill's folder, as a full path." }, as: { ...KEY_FIELD, description: "Another short name for the copy, when its own is taken." } },
          required: ["folder"],
          additionalProperties: false,
        },
      },
      isAvailable: () => known,
      run: (args) => {
        const as = optionalText(args, "as");
        return after(importSkill({ folder: requiredTextArgument(args, "folder"), ...(as === undefined ? {} : { as }) }));
      },
    }),
    [known],
  );

  useAction(
    () => ({
      descriptor: {
        key: "skill.library.add",
        kind: ACTION_KINDS.write,
        description: "Add a local folder of SKILL.md packages as a skill library, by a name the person gives it. Nothing in it is copied, installed or run.",
        arguments: { type: "object", properties: { name: { type: "string", description: "What the person calls the library." }, path: { type: "string", description: "The folder's full path." } }, required: ["name", "path"], additionalProperties: false },
      },
      isAvailable: () => known,
      run: (args) => after(addSkillLibrary({ name: requiredTextArgument(args, "name"), path: requiredTextArgument(args, "path") })),
    }),
    [known],
  );

  useAction(
    () => ({
      descriptor: {
        key: "skill.library.remove",
        kind: ACTION_KINDS.write,
        description: "Forget a skill library. Its folder is left as it is; a character that has one of its skills keeps it, shown as missing.",
        arguments: { type: "object", properties: { id: { type: "string", enum: enumOf(libraries), description: "The library's id, from the skills listing." } }, required: ["id"], additionalProperties: false },
      },
      isAvailable: () => libraries.length > 0,
      run: (args) => after(removeSkillLibrary(requiredTextArgument(args, "id"))),
    }),
    [libraries.join("|")],
  );
};
