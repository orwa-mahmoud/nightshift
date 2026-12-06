/** A record's field as given, or null when it is missing or blank: an empty field names nothing. */
export const textOrNull = (value: string | null | undefined): string | null => (value === undefined || value === null || value === "" ? null : value);

/** Orders text by code unit, the same on every machine and in every locale, as file and record names are listed. */
export const compareText = (a: string, b: string): number => {
  if (a === b) return 0;
  return a < b ? -1 : 1;
};

/** The text without any of `characters` at its end; a loop, so a long run of them costs one pass. */
export const trimTrailing = (text: string, characters: string): string => {
  let end = text.length;
  while (end > 0 && characters.includes(text.charAt(end - 1))) end -= 1;
  return text.slice(0, end);
};
