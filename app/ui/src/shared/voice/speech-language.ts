import { LINE_BREAK } from "@shared/markdown/parse";
import type { Voice } from "./port";

const baseOf = (tag: string): string => tag.split("-")[0]?.toLowerCase() ?? tag.toLowerCase();

/** True when two tags name the same language, whatever their regions. */
export const sameLanguage = (a: string, b: string): boolean => baseOf(a) === baseOf(b);

/**
 * The language to dictate and read in: the one the person picked, or the app's language in the
 * regional form the browser lists for it, so English spoken in Britain is heard as British English.
 */
export const speechLanguageOf = (picked: string | null, appLanguage: string, browserLanguages: readonly string[]): string =>
  picked ?? browserLanguages.find((tag) => sameLanguage(tag, appLanguage)) ?? appLanguage;

/**
 * The voice to read `language` in: the one the person picked while the engine still has it, else
 * a voice of exactly that language, else one of the same language from another region. Null leaves
 * the choice to the engine.
 */
export const voiceFor = (voices: readonly Voice[], language: string, pickedId: string | undefined): Voice | null =>
  voices.find((voice) => voice.id === pickedId) ??
  voices.find((voice) => voice.language.toLowerCase() === language.toLowerCase()) ??
  voices.find((voice) => sameLanguage(voice.language, language)) ??
  null;

const FENCE_MARKS = ["```", "~~~"] as const;
const WHITESPACE = /\s/;
const IMAGE = /!\[([^\]]*)\]\((?:[^()]|\([^()]*\))*\)/g;
const LINE_MARK = /^\s{0,3}(#{1,6}\s+|>\s?|[-*+]\s+|\d+[.)]\s+)/gm;
const EMPHASIS = /(\*\*|__|\*|_|~~|`)/g;

/** Whether `at` starts a line: the text's start, or just after a line break. */
const startsLine = (text: string, at: number): boolean => at === 0 || LINE_BREAK.test(text[at - 1] ?? "");

/**
 * The text without its fence lines: from the start of a line, through any blank lines and spaces
 * before it, a fence mark and the rest of its line.
 */
const withoutFences = (text: string): string => {
  let out = "";
  let kept = 0;
  let at = 0;
  while (at < text.length) {
    if (!startsLine(text, at)) {
      at += 1;
      continue;
    }
    let mark = at;
    while (mark < text.length && WHITESPACE.test(text[mark] ?? "")) mark += 1;
    if (!FENCE_MARKS.some((fence) => text.startsWith(fence, mark))) {
      at = mark + 1;
      continue;
    }
    let end = mark + FENCE_MARKS[0].length;
    while (end < text.length && !LINE_BREAK.test(text[end] ?? "")) end += 1;
    out += text.slice(kept, at);
    kept = end;
    at = end;
  }
  return out + text.slice(kept);
};

/** Where the parenthesis that stands open at `from` is closed, past any pair opened after it; -1 where it never is. */
const closingAt = (text: string, from: number): number => {
  let open = 1;
  for (let at = from; at < text.length; at += 1) {
    if (text[at] === "(") open += 1;
    else if (text[at] === ")") open -= 1;
    if (open === 0) return at;
  }
  return -1;
};

/**
 * The text with each link `[words](target)` written as its words: the words run to the first
 * closing bracket, and the target to the parenthesis that closes its own, past any pair inside it.
 */
const withoutLinks = (text: string): string => {
  let out = "";
  let kept = 0;
  for (let open = text.indexOf("["); open !== -1; ) {
    const close = text.indexOf("]", open + 1);
    if (close === -1) break;
    if (close === open + 1 || text[close + 1] !== "(") {
      open = text.indexOf("[", close + 1);
      continue;
    }
    const target = closingAt(text, close + 2);
    // With no closing parenthesis left, no later bracket is a link either.
    if (target === -1) break;
    out += text.slice(kept, open) + text.slice(open + 1, close);
    kept = target + 1;
    open = text.indexOf("[", kept);
  }
  return out + text.slice(kept);
};

/** A message as it is spoken: its words, without the marks Markdown writes around them. */
export const speakable = (text: string): string =>
  withoutLinks(withoutFences(text).replace(IMAGE, "$1")).replace(LINE_MARK, "").replace(EMPHASIS, "").trim();
