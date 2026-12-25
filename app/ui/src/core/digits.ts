import type { SyntheticEvent } from "react";

/** The zero of each script whose keyboards type digits of their own: Arabic, Persian, Devanagari and full-width. Its other digits follow it. */
const ZEROS = [0x0660, 0x06f0, 0x0966, 0xff10];
const DIGITS = 10;

const latinOf = (letter: string): string => {
  const code = letter.charCodeAt(0);
  const zero = ZEROS.find((each) => code >= each && code < each + DIGITS);
  return zero === undefined ? letter : String(code - zero);
};

/** The text with every digit as a Latin one, as the app shows its numbers. */
export const withLatinDigits = (text: string): string => Array.from(text, latinOf).join("");

/** Turns the digits typed in a number's box into Latin ones before the box reads them, since it drops any other. Letters still being composed are left alone. */
export const takeEveryDigit = ({ target, nativeEvent }: SyntheticEvent<HTMLElement>): void => {
  if (!(target instanceof HTMLInputElement) || Reflect.get(nativeEvent, "isComposing") === true) return;
  const latin = withLatinDigits(target.value);
  if (latin === target.value) return;
  const { selectionStart, selectionEnd } = target;
  target.value = latin;
  target.setSelectionRange(selectionStart, selectionEnd);
};
