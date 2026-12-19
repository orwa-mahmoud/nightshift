import type { Character, CharacterChange, CharacterSeat, CharacterSkill } from "@contracts/characters";
import { characterSeatOf, seatChoiceOf } from "@shared/characters/characters";

/** One preferred seat as the form holds it: a model picker's value and an effort. */
export interface SeatRow {
  /** Keeps a row's fields in place while rows above it are removed. */
  readonly key: number;
  readonly choice: string | null;
  readonly effort: string | null;
}

/** A character as the form holds it while the person writes it. */
export interface CharacterDraft {
  readonly name: string;
  readonly avatar: string;
  readonly instructions: string;
  readonly seats: readonly SeatRow[];
  readonly skills: readonly CharacterSkill[];
  /** The example it starts from; null for one made from nothing. */
  readonly example: string | null;
}

export const EMPTY_DRAFT: CharacterDraft = { name: "", avatar: "", instructions: "", seats: [], skills: [], example: null };

/** A character's fields, as the form starts with them for a change. */
export const draftOf = (character: Character): CharacterDraft => ({
  name: character.name,
  avatar: character.avatar,
  instructions: character.instructions,
  seats: character.preferredSeats.map((seat, index) => ({ key: index, choice: seatChoiceOf(seat), effort: seat.effort })),
  skills: [...character.skills],
  example: character.example,
});

/** The preferred seats the form holds, without a row where no agent is picked. */
export const seatsOf = (rows: readonly SeatRow[]): CharacterSeat[] =>
  rows.flatMap((row) => {
    const seat = row.choice === null ? null : characterSeatOf(row.choice, row.effort);
    return seat === null ? [] : [seat];
  });

const same = (left: unknown, right: unknown): boolean => JSON.stringify(left) === JSON.stringify(right);

type TextField = "name" | "avatar" | "instructions";

/** A new character: its name and every other field the person filled in. */
export const creationOf = (draft: CharacterDraft): CharacterChange => {
  const seats = seatsOf(draft.seats);
  const text = (field: Exclude<TextField, "name">) => (draft[field].trim() === "" ? {} : { [field]: draft[field].trim() });
  return {
    name: draft.name.trim(),
    ...text("avatar"),
    ...text("instructions"),
    ...(seats.length === 0 ? {} : { preferredSeats: seats }),
    ...(draft.skills.length === 0 ? {} : { skills: [...draft.skills] }),
    ...(draft.example === null ? {} : { example: draft.example }),
  };
};

/** A change to a character: only the fields the person changed. */
export const changeOf = (character: Character, draft: CharacterDraft): CharacterChange => {
  const seats = seatsOf(draft.seats);
  const text = (field: TextField) => (draft[field].trim() === character[field] ? {} : { [field]: draft[field].trim() });
  return {
    ...text("name"),
    ...text("avatar"),
    ...text("instructions"),
    ...(same(seats, character.preferredSeats) ? {} : { preferredSeats: seats }),
    ...(same(draft.skills, character.skills) ? {} : { skills: [...draft.skills] }),
  };
};
