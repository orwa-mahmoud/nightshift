import type { CharactersResponse } from "@contracts/characters";
import { CHARACTER_EXAMPLES, CHARACTER_SCOPES } from "@contracts/characters";
import { ACTION_KINDS, NO_ARGUMENTS } from "@contracts/catalog";
import { useAction } from "@shared/catalog/context";
import { characterChangeArgument, characterChoiceArgument, characterFieldsSchema } from "@shared/characters/requests";
import type { CharacterChanges } from "./use-character-changes";
import { enumOf, requiredTextArgument } from "@shared/catalog/arguments";

/** The characters' actions for the assistant, the same changes the page's own controls make. */
export const useCharacterActions = (response: CharactersResponse | undefined, changes: CharacterChanges): void => {
  const characters = response?.characters ?? [];
  const active = characters.filter((character) => !character.retired).map((character) => character.id);
  const retired = characters.filter((character) => character.retired).map((character) => character.id);
  const known = response !== undefined;
  const idOf = (ids: readonly string[]) => ({ type: "string", enum: enumOf(ids), description: "The character's id." }) as const;

  useAction(
    () => ({
      descriptor: {
        key: "character.create",
        kind: ACTION_KINDS.write,
        description: "Make a character the person can give an agent: a name, and any of its instructions, mark, preferred seats and skills. An example is only a starting point; none is required.",
        arguments: NO_ARGUMENTS,
        jsonSchema: {
          type: "object",
          properties: { ...characterFieldsSchema, example: { type: "string", enum: Object.values(CHARACTER_EXAMPLES), description: "The example it starts from, if any." } },
          required: ["name"],
          additionalProperties: false,
        },
      },
      isAvailable: () => known,
      run: (args) => {
        requiredTextArgument(args, "name");
        return changes.create(characterChangeArgument(args));
      },
    }),
    [known],
  );

  useAction(
    () => ({
      descriptor: {
        key: "character.change",
        kind: ACTION_KINDS.write,
        description: "Change a character: only the fields named change. Renaming keeps what it did under the name it had then.",
        arguments: NO_ARGUMENTS,
        jsonSchema: { type: "object", properties: { id: idOf(active), ...characterFieldsSchema }, required: ["id"], additionalProperties: false },
      },
      isAvailable: () => active.length > 0,
      // Only a character's own fields are read from the call, so its id is never taken for one.
      run: (args) => changes.change(requiredTextArgument(args, "id"), characterChangeArgument(args)),
    }),
    [active.join("|")],
  );

  useAction(
    () => ({
      descriptor: {
        key: "character.retire",
        kind: ACTION_KINDS.write,
        description: "Retire a character: it is no longer offered for new work, and everything it did keeps its name. Nothing is deleted.",
        arguments: { type: "object", properties: { id: idOf(active) }, required: ["id"], additionalProperties: false },
      },
      isAvailable: () => active.length > 0,
      run: (args) => changes.retire(requiredTextArgument(args, "id")),
    }),
    [active.join("|")],
  );

  useAction(
    () => ({
      descriptor: {
        key: "character.restore",
        kind: ACTION_KINDS.write,
        description: "Bring a retired character back, so it is offered for new work again.",
        arguments: { type: "object", properties: { id: idOf(retired) }, required: ["id"], additionalProperties: false },
      },
      isAvailable: () => retired.length > 0,
      run: (args) => changes.restore(requiredTextArgument(args, "id")),
    }),
    [retired.join("|")],
  );

  useAction(
    () => ({
      descriptor: {
        key: "character.choose",
        kind: ACTION_KINDS.write,
        description:
          "Choose the character for the person's default, a project, a conversation or a council participant; the narrowest choice applies. A null character clears that scope's choice, so a wider one applies again. It never changes an agent's seat.",
        arguments: NO_ARGUMENTS,
        jsonSchema: {
          type: "object",
          properties: {
            scope: { type: "string", enum: Object.values(CHARACTER_SCOPES) },
            target: { type: "string", description: "The project, conversation or participant, by the id its own list gives it; left out for the person's default." },
            council: { type: "string", description: "For a participant: its council's id." },
            character: { type: ["string", "null"], enum: [...active, null], description: "The character's id, or null to clear." },
          },
          required: ["scope", "character"],
          additionalProperties: false,
        },
      },
      isAvailable: () => known,
      run: (args) => changes.choose(characterChoiceArgument(args)),
    }),
    [known, active.join("|")],
  );
};
