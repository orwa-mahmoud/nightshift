/** The short name a title gives: its letters without accents, and its digits, in lowercase words joined by hyphens. Empty for a title in another script. */
export const shortNameOf = (title: string): string =>
  title
    .normalize("NFKD")
    .replace(/\p{M}/gu, "")
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-|-$/g, "");
