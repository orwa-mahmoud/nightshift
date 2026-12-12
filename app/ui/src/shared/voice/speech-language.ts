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

const FENCE = /^\s*(```|~~~).*$/gm;
const IMAGE = /!\[([^\]]*)\]\([^)]*\)/g;
const LINK = /\[([^\]]+)\]\([^)]*\)/g;
const LINE_MARK = /^\s{0,3}(#{1,6}\s+|>\s?|[-*+]\s+|\d+[.)]\s+)/gm;
const EMPHASIS = /(\*\*|__|\*|_|~~|`)/g;

/** A message as it is spoken: its words, without the marks Markdown writes around them. */
export const speakable = (text: string): string =>
  text.replace(FENCE, "").replace(IMAGE, "$1").replace(LINK, "$1").replace(LINE_MARK, "").replace(EMPHASIS, "").trim();
