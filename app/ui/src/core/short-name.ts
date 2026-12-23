/** The short name a title gives: its letters without accents, and its digits, in lowercase words joined by hyphens. Empty for a title in another script. */
export const shortNameOf = (title: string): string =>
  title
    .normalize("NFKD")
    .replace(/\p{M}/gu, "")
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-|-$/g, "");

const SHORT_NAME = /^[a-z0-9]+(?:-[a-z0-9]+)*$/;

/** Whether `name` is written as a short name is: lowercase English letters and digits, in words joined by single hyphens. */
export const isShortName = (name: string): boolean => SHORT_NAME.test(name);
