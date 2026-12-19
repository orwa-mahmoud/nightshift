import type { SkillRef } from "./skills.js";

/**
 * Characters: optional, persistent identities a person gives the agents they work with. Nothing
 * requires one: an ordinary session has none, and a council mixes participants with and without.
 * A character is the person's own, kept in their app folder; its name, its one instructions text
 * and its skills shape how the agent is addressed and told to work, and confer no privilege. A
 * character never chooses a provider by itself: its preferred seats are suggestions the person
 * applies, and a session keeps its own host, connection and model when its character changes.
 */

/** Names a person might start from; each is an editable example, none is a required role. */
export const CHARACTER_EXAMPLES = {
  owner: "owner",
  chiefOfStaff: "chief of staff",
  architect: "architect",
  manager: "manager",
  engineer: "engineer",
  inspector: "inspector",
  tester: "tester",
  archivist: "archivist",
  maintenanceEngineer: "maintenance engineer",
  watchman: "watchman",
} as const;

/** A seat a character prefers, as a suggestion the person applies. */
export interface CharacterSeat {
  readonly host: string;
  readonly connection: string | null;
  readonly model: string | null;
  readonly effort: string | null;
}

/** A skill a character has, by its source and key; one not enabled is kept but not offered to the agent. */
export interface CharacterSkill extends SkillRef {
  readonly enabled: boolean;
}

export interface Character {
  /** Stable: independent of its name, model, host, provider and every session it is used in. */
  readonly id: string;
  readonly name: string;
  /** How it thinks and works: the one text the agent is told when it acts as this character. */
  readonly instructions: string;
  /** A short mark the screens show beside its name: an emoji or one or two letters. */
  readonly avatar: string;
  readonly preferredSeats: readonly CharacterSeat[];
  /** Its skills in the person's order. One whose source no longer offers it stays until removed. */
  readonly skills: readonly CharacterSkill[];
  /** The example it was started from, when it was; null for one made from nothing. */
  readonly example: string | null;
  /** A retired character is not offered for new work; everything it did keeps its name. */
  readonly retired: boolean;
  readonly createdAt: string;
}

/** A new character, or a change to one: each field named is set, the rest stay. */
export interface CharacterChange {
  readonly name?: string;
  readonly instructions?: string;
  readonly avatar?: string;
  readonly preferredSeats?: readonly CharacterSeat[];
  /** Every skill it has after the change; a skill added must be one its source offers. */
  readonly skills?: readonly CharacterSkill[];
  readonly example?: string | null;
  readonly retired?: boolean;
}

/** Where a character is chosen; the narrowest choice made applies. */
export const CHARACTER_SCOPES = { person: "person", project: "project", session: "session", participant: "participant" } as const;
export type CharacterScope = (typeof CHARACTER_SCOPES)[keyof typeof CHARACTER_SCOPES];

/** The character that applies somewhere, and where that choice was made; `character` null is none. */
export interface EffectiveCharacter {
  readonly character: string | null;
  readonly from: CharacterScope | null;
}

/** A choice of character in one scope: `character` null clears it, so a wider choice applies again. */
export interface CharacterChoice {
  readonly scope: CharacterScope;
  /** The project, session or council participant the choice is for; left out for the person's own default. */
  readonly target?: string;
  /** For a participant: its council. */
  readonly council?: string;
  readonly character: string | null;
}

/** One piece of work a character did, as it was recorded at the time: who acted, on which seat. */
export interface CharacterWork {
  readonly kind: "session" | "participant";
  /** The session's id, or the participant's council and id. */
  readonly id: string;
  readonly council: string | null;
  readonly title: string;
  readonly host: string;
  readonly model: string | null;
  /** The character's name when it was chosen there. */
  readonly nameThen: string;
  readonly at: string;
}

export interface CharactersResponse {
  readonly characters: readonly Character[];
  /** The person's own default character; null for none. */
  readonly personDefault: string | null;
  /** The person's choice for each project, by project id. */
  readonly projects: Readonly<Record<string, string>>;
}

/** A character just made or changed. */
export interface CharacterResponse {
  readonly character: Character;
}

/** What a character did, newest first. */
export interface CharacterWorkResponse {
  readonly work: readonly CharacterWork[];
}

export const CHARACTER_PATHS = {
  /** GET a `CharactersResponse`; POST a `CharacterChange` to make one, answered with a `CharacterResponse`. */
  characters: "/api/characters",
  /** PATCH a `CharacterChange`, answered with a `CharacterResponse`; a retired character is kept, never deleted. */
  character: (id: string) => `/api/characters/${encodeURIComponent(id)}`,
  /** GET a `CharacterWorkResponse`: what the character did, as it was recorded at the time. */
  work: (id: string) => `/api/characters/${encodeURIComponent(id)}/work`,
  /** POST a `CharacterChoice`, answered with the `CharactersResponse` after it. */
  choices: "/api/characters/choices",
} as const;
