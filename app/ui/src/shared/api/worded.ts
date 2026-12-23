import type { HealthValue, HealthWords } from "@contracts/health";
import { leftToRight } from "@core/direction";
import { formatDateTime } from "@core/format";
import { fromHome } from "@core/home";
import { SECOND_MS } from "@core/time";
import type { i18n as I18n } from "i18next";

/** A placeholder in a wording, by the name of the value it takes. */
const PLACEHOLDER = /\{\{(\w+)\}\}/g;

/** What words the core's sentences: the i18n instance, in the reader's language, the namespace that holds their words, and the place in it of the phrases inside a sentence. */
export interface Wording {
  readonly i18n: I18n;
  readonly ns: string;
  /** Left out where no sentence names a phrase. */
  readonly phrases?: string;
  /** The person's home folder, written as `~` in the paths a sentence names; left out, they stay whole. */
  readonly home?: string | null;
}

/** The language the reader reads the app in. */
const languageOf = (wording: Wording): string => wording.i18n.resolvedLanguage ?? wording.i18n.language;

/** A moment on the reader's clock; the number itself when it is too large to be one. */
const momentOf = (language: string, seconds: number): string => {
  const at = new Date(seconds * SECOND_MS);
  return Number.isNaN(at.getTime()) ? String(seconds) : formatDateTime(language, at);
};

/** The phrase a value names, in the reader's language; `null` when a phrase in it has no wording. */
const valueOf = (wording: Wording, value: HealthValue): string | null => {
  if (typeof value === "string") return leftToRight(fromHome(value, wording.home ?? null));
  if ("at" in value) return momentOf(languageOf(wording), value.at);
  if ("all" in value) {
    const all: string[] = [];
    for (const each of value.all) {
      const said = valueOf(wording, each);
      if (said === null) return null;
      all.push(said);
    }
    return new Intl.ListFormat(languageOf(wording), { type: value.or ? "disjunction" : "conjunction" }).format(all);
  }
  return wording.phrases === undefined ? null : worded(wording, wording.phrases, value);
};

/** The sentence `words` stands for, worded at `place` in the reader's language; `null` when it, or a phrase inside it, has no wording, or its wording names a value the core did not send. */
export const worded = (wording: Wording, place: string, words: HealthWords): string | null => {
  // The key comes from the core's answer, so its wording is read as data and filled in by hand.
  const template: unknown = wording.i18n.getResource(languageOf(wording), wording.ns, `${place}.${words.key}`);
  if (typeof template !== "string") return null;
  const values = new Map<string, string>();
  for (const [name, value] of Object.entries(words.values)) {
    const said = valueOf(wording, value);
    if (said === null) return null;
    values.set(name, said);
  }
  if ([...template.matchAll(PLACEHOLDER)].some(([, name]) => name === undefined || !values.has(name))) return null;
  return template.replaceAll(PLACEHOLDER, (_, name: string) => values.get(name) ?? "");
};
