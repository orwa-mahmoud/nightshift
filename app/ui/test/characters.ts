import type { Character, CharactersResponse, EffectiveCharacter } from "@contracts/characters";

/** No character applies: the default for a conversation or a participant. */
export const NO_CHARACTER: EffectiveCharacter = { character: null, from: null };

/** A character in use, made from nothing, with nothing said about it beyond its name. */
export const characterOf = (id: string, name: string, overrides: Partial<Character> = {}): Character => ({
  id,
  name,
  description: "",
  instructions: "",
  specialties: [],
  style: "",
  avatar: "",
  preferredSeats: [],
  example: null,
  retired: false,
  createdAt: "2026-12-13T09:00:00Z",
  ...overrides,
});

/** The characters as the server sends them, with no choices made unless the overrides make them. */
export const charactersOf = (characters: readonly Character[], overrides: Partial<CharactersResponse> = {}): CharactersResponse => ({
  characters,
  personDefault: null,
  projects: {},
  ...overrides,
});
