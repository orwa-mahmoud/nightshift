import { CHARACTER_EXAMPLES } from "@contracts/characters";

/** The examples a character can start from, by the name their words go by. */
export type ExampleKey = keyof typeof CHARACTER_EXAMPLES;
export const EXAMPLE_KEYS = Object.keys(CHARACTER_EXAMPLES) as ExampleKey[];
