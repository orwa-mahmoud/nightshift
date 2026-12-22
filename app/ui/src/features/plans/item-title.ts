/** The number a title's writer opened it with, as a punch list's are. */
const NUMBER = /^\d+[.)]\s+/;

/** An item's title with its number: the one its writer gave it, else `number`. */
export const numberedTitle = (item: Readonly<{ title: string; number: number }>): string =>
  NUMBER.test(item.title) ? item.title : `${String(item.number)}. ${item.title}`;

/** An item's title without the number it opens with. */
export const plainTitle = (title: string): string => title.replace(NUMBER, "");
