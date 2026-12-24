import type { CharacterChange, CharacterChoice, CharacterResponse, CharactersResponse, CharacterWorkResponse } from "@contracts/characters";
import { CHARACTER_PATHS } from "@contracts/characters";
import { QUERY_KEYS } from "@core/constants";
import { type QueryClient, useQuery } from "@tanstack/react-query";
import { getJson, sendJson } from "../api/client";
import { takeAnswer } from "../api/take-answer";

/** Every character, retired ones included, and the person's own and per-project choices. */
export const useCharacters = () => useQuery({ queryKey: QUERY_KEYS.characters, queryFn: ({ signal }) => getJson<CharactersResponse>(CHARACTER_PATHS.characters, signal) });

/** What one character did, as it was recorded at the time; read only once asked for. */
export const useCharacterWork = (characterId: string | null) =>
  useQuery({
    queryKey: QUERY_KEYS.characterWork(characterId ?? ""),
    queryFn: ({ signal }) => getJson<CharacterWorkResponse>(CHARACTER_PATHS.work(characterId ?? ""), signal),
    enabled: characterId !== null,
  });

export const createCharacter = (change: CharacterChange) => sendJson<CharacterResponse>(CHARACTER_PATHS.characters, "POST", change);

export const changeCharacter = (characterId: string, change: CharacterChange) => sendJson<CharacterResponse>(CHARACTER_PATHS.character(characterId), "PATCH", change);

/** Answered with the characters and every choice as they stand after it. */
export const chooseCharacter = (choice: CharacterChoice) => sendJson<CharactersResponse>(CHARACTER_PATHS.choices, "POST", choice);

/**
 * After a character or a choice changes: the characters are read again, or taken from the answer
 * when it carries them, and so is everything that shows an effective character, the conversations
 * and the councils. The live event does the same for a change made anywhere else.
 */
export const refreshCharacters = (queryClient: QueryClient, after?: CharactersResponse): void => {
  if (after === undefined) void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.characters });
  else takeAnswer(queryClient, QUERY_KEYS.characters, after);
  void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.chatSessions });
  void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.everyCouncil });
  void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.everyCouncilList });
};
