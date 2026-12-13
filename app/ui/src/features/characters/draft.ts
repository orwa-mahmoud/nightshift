import type { Character, CharacterChange, CharacterSeat } from "@contracts/characters";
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
  readonly description: string;
  readonly instructions: string;
  readonly specialties: readonly string[];
  readonly style: string;
  readonly seats: readonly SeatRow[];
  /** The example it starts from; null for one made from nothing. */
  readonly example: string | null;
}

export const EMPTY_DRAFT: CharacterDraft = { name: "", avatar: "", description: "", instructions: "", specialties: [], style: "", seats: [], example: null };

/** A character's fields, as the form starts with them for a change. */
export const draftOf = (character: Character): CharacterDraft => ({
  name: character.name,
  avatar: character.avatar,
  description: character.description,
  instructions: character.instructions,
  specialties: [...character.specialties],
  style: character.style,
  seats: character.preferredSeats.map((seat, index) => ({ key: index, choice: seatChoiceOf(seat), effort: seat.effort })),
  example: character.example,
});

/** The preferred seats the form holds, without a row where no agent is picked. */
export const seatsOf = (rows: readonly SeatRow[]): CharacterSeat[] =>
  rows.flatMap((row) => {
    const seat = row.choice === null ? null : characterSeatOf(row.choice, row.effort);
    return seat === null ? [] : [seat];
  });

const sameSeats = (left: readonly CharacterSeat[], right: readonly CharacterSeat[]): boolean => JSON.stringify(left) === JSON.stringify(right);

const sameList = (left: readonly string[], right: readonly string[]): boolean => left.length === right.length && left.every((value, index) => value === right[index]);

/** A new character: its name and every other field the person filled in. */
export const creationOf = (draft: CharacterDraft): CharacterChange => {
  const seats = seatsOf(draft.seats);
  const text = (field: "avatar" | "description" | "instructions" | "style") => (draft[field].trim() === "" ? {} : { [field]: draft[field].trim() });
  return {
    name: draft.name.trim(),
    ...text("avatar"),
    ...text("description"),
    ...text("instructions"),
    ...text("style"),
    ...(draft.specialties.length === 0 ? {} : { specialties: [...draft.specialties] }),
    ...(seats.length === 0 ? {} : { preferredSeats: seats }),
    ...(draft.example === null ? {} : { example: draft.example }),
  };
};

/** A change to a character: only the fields the person changed. */
export const changeOf = (character: Character, draft: CharacterDraft): CharacterChange => {
  const seats = seatsOf(draft.seats);
  const text = (field: "name" | "avatar" | "description" | "instructions" | "style") => (draft[field].trim() === character[field] ? {} : { [field]: draft[field].trim() });
  return {
    ...text("name"),
    ...text("avatar"),
    ...text("description"),
    ...text("instructions"),
    ...text("style"),
    ...(sameList(draft.specialties, character.specialties) ? {} : { specialties: [...draft.specialties] }),
    ...(sameSeats(seats, character.preferredSeats) ? {} : { preferredSeats: seats }),
  };
};
