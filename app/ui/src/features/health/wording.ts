import type { HealthFinding, HealthValue, HealthWords } from "@contracts/health";
import type { i18n as I18n } from "i18next";

/** Where the Health words keep Doctor's sentences: what it found, what to do, and the phrases inside either. */
const PLACES = { found: "doctor.found", advice: "doctor.advice", phrase: "doctor.phrase" } as const;
type Place = (typeof PLACES)[keyof typeof PLACES];

/** Left-to-right isolation, so a command, a path or a name reads as written inside a right-to-left sentence. */
const LEFT_TO_RIGHT = "\u2066";
const END_ISOLATE = "\u2069";

/** A placeholder in a wording, by the name of the value it takes. */
const PLACEHOLDER = /\{\{(\w+)\}\}/g;

/** What words Doctor's sentences: the i18n instance, in the reader's language, and the namespace of the Health words. */
export interface Wording {
  readonly i18n: I18n;
  readonly ns: string;
}

/** The language the reader reads the app in. */
const languageOf = (wording: Wording): string => wording.i18n.resolvedLanguage ?? wording.i18n.language;

/** The phrase a value names, in the reader's language; `null` when a phrase in it has no wording. */
const valueOf = (wording: Wording, value: HealthValue): string | null => {
  if (typeof value === "string") return `${LEFT_TO_RIGHT}${value}${END_ISOLATE}`;
  if ("all" in value) {
    const all: string[] = [];
    for (const each of value.all) {
      const said = valueOf(wording, each);
      if (said === null) return null;
      all.push(said);
    }
    return new Intl.ListFormat(languageOf(wording), { type: value.or ? "disjunction" : "conjunction" }).format(all);
  }
  return worded(wording, PLACES.phrase, value);
};

/** The sentence `words` stands for, in the reader's language; `null` when it, or a phrase inside it, has no wording, or its wording names a value Doctor did not send. */
const worded = (wording: Wording, place: Place, words: HealthWords): string | null => {
  // The key comes from Doctor's answer, so its wording is read as data and filled here.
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

/** What Doctor found, in the reader's language, or in Doctor's own words when the app has none for it. */
export const foundText = (wording: Wording, finding: HealthFinding): string => worded(wording, PLACES.found, finding.words) ?? finding.text;

/** What to do about a finding, in the reader's language, or in Doctor's own words when the app has none for it; `null` when nothing is to be done. */
export const adviceText = (wording: Wording, finding: HealthFinding): string | null => {
  if (finding.action === null) return null;
  return (finding.advice === null ? null : worded(wording, PLACES.advice, finding.advice)) ?? finding.action;
};
