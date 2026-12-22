const LEFT_TO_RIGHT = "\u2066";
const END_ISOLATE = "\u2069";

/** A command, a path, a name or a date kept as written inside a right-to-left sentence. */
export const leftToRight = (value: string): string => `${LEFT_TO_RIGHT}${value}${END_ISOLATE}`;
