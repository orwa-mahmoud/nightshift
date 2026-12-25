import type { CharacterChange, CharacterChoice, CharactersResponse } from "@contracts/characters";
import { chooseCharacter, createCharacter, changeCharacter, refreshCharacters } from "@shared/characters/api";
import { useQueryClient } from "@tanstack/react-query";

/** Every change the page makes, each the same for a click and for the assistant, followed by reading the characters again. */
export const useCharacterChanges = () => {
  const queryClient = useQueryClient();
  const after = async <T,>(change: Promise<T>): Promise<T> => {
    const result = await change;
    refreshCharacters(queryClient);
    return result;
  };
  const afterChoice = async (choice: CharacterChoice): Promise<CharactersResponse> => {
    const result = await chooseCharacter(choice);
    refreshCharacters(queryClient, result);
    return result;
  };
  return {
    create: (change: CharacterChange) => after(createCharacter(change)),
    change: (id: string, change: CharacterChange) => after(changeCharacter(id, change)),
    retire: (id: string) => after(changeCharacter(id, { retired: true })),
    restore: (id: string) => after(changeCharacter(id, { retired: false })),
    choose: afterChoice,
  };
};

export type CharacterChanges = ReturnType<typeof useCharacterChanges>;
