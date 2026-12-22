import { parseInline, plainText } from "@shared/markdown/parse";

/** The number a title's writer opened it with, as a punch list's are. */
const NUMBER = /^\d+[.)]\s+/;

/** An item's title with its number: the one its writer gave it, else `number`. */
export const numberedTitle = (item: Readonly<{ title: string; number: number }>): string =>
  NUMBER.test(item.title) ? item.title : `${String(item.number)}. ${item.title}`;

/** A title where only plain text can stand, such as a button's name for a screen reader. */
export const titleText = (title: string): string => plainText(parseInline(title));

/** An item's title with its number, as plain text, such as in a list to pick from. */
export const itemLabel = (item: Readonly<{ title: string; number: number }>): string => titleText(numberedTitle(item));

/** An item's title without the number it opens with. */
export const plainTitle = (title: string): string => title.replace(NUMBER, "");
