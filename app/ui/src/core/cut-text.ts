/** The first half of a character that takes two places, such as an emoji, left at the end by a cut between them. */
const HALF_A_CHARACTER = /[\uD800-\uDBFF]$/;

/** The start of a text, `most` places long at the most, never ending in half a character. */
export const cutText = (text: string, most: number): string => (text.length > most ? text.slice(0, most).replace(HALF_A_CHARACTER, "") : text);
