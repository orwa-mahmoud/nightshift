/** The most marks a name's short sign can hold: an emoji, or one or two letters. */
const MARK_MAX = 2;

/** Whether `text` is short enough for a round sign beside a name, an emoji of several parts counting once. */
export const fitsMark = (text: string): boolean => [...new Intl.Segmenter(undefined, { granularity: "grapheme" }).segment(text.trim())].length <= MARK_MAX;
