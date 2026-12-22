import { parseInline, plainText } from "@shared/markdown/parse";

/** The number a title's writer opened it with, as a punch list's are. */
const NUMBER = /^\d+[.)]\s+/;

/** An item's title with its number: the one its writer gave it, else `number`. */
export const numberedTitle = (item: Readonly<{ title: string; number: number }>): string =>
  NUMBER.test(item.title) ? item.title : `${String(item.number)}. ${item.title}`;

/** The same where a line holds plain text only, such as one of a list to pick from. */
export const itemLabel = (item: Readonly<{ title: string; number: number }>): string => plainText(parseInline(numberedTitle(item)));

/** An item's title without the number it opens with. */
export const plainTitle = (title: string): string => title.replace(NUMBER, "");
