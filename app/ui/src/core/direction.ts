const LEFT_TO_RIGHT = "\u2066";
const FIRST_STRONG = "\u2068";
const END_ISOLATE = "\u2069";

/** A command, a path, a name or a date kept as written inside a right-to-left sentence. */
export const leftToRight = (value: string): string => `${LEFT_TO_RIGHT}${value}${END_ISOLATE}`;

/** A title or a name in any language, kept whole and in its own order inside a sentence. */
export const inOwnOrder = (value: string): string => `${FIRST_STRONG}${value}${END_ISOLATE}`;
