import { CHARACTER_EXAMPLES, type Character } from "@contracts/characters";
import type { TimelineSeat } from "@contracts/timeline";
import { useCharacters } from "@shared/characters/api";
import { usePlainView } from "@shared/characters/characters";
import { useMemo } from "react";
import type { CastSeat, CharacterTag } from "./cast";
import { type Expression, EXPRESSIONS } from "./scene/figure";

/** The examples whose characters move in a way of their own; everyone else moves alike. */
const EXPRESSIVE: Partial<Readonly<Record<string, Expression>>> = { [CHARACTER_EXAMPLES.inspector]: EXPRESSIONS.inspector };

/** A character as the floor shows it: the name it had in the shift, and its own mark, or else the first letter of that name. */
export const tagOf = ({ id, name }: NonNullable<TimelineSeat["character"]>, characters: readonly Pick<Character, "id" | "avatar" | "example">[]): CharacterTag => {
  const known = characters.find((character) => character.id === id);
  const mark = known === undefined || known.avatar === "" ? (Array.from(name)[0] ?? "").toUpperCase() : known.avatar;
  return { name, mark, expression: EXPRESSIVE[known?.example ?? ""] ?? null };
};

const NONE: readonly Character[] = [];

/** The stretches of a shift with their characters as they are shown: none of them for a person who wants agents plain. */
export const useCastSeats = (seats: readonly TimelineSeat[]): readonly CastSeat[] => {
  const characters = useCharacters().data?.characters ?? NONE;
  const plain = usePlainView();
  return useMemo(() => seats.map((seat) => ({ ...seat, character: plain || seat.character == null ? null : tagOf(seat.character, characters) })), [seats, characters, plain]);
};
