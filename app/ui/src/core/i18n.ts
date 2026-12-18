import i18next, { type BackendModule, type ReadCallback } from "i18next";
import { initReactI18next } from "react-i18next";
import { NAMESPACES } from "./constants";
import { SOURCE_LANGUAGE } from "./languages";

/** Every word file, loaded only when a page asks for its area in the active language. */
const WORD_FILES = import.meta.glob<Record<string, unknown>>("../locales/*/*.json", { import: "default" });

export const wordFileLoader = (language: string, namespace: string) => WORD_FILES[`../locales/${language}/${namespace}.json`];

const wordFilesBackend: BackendModule = {
  type: "backend",
  init: () => undefined,
  read(language: string, namespace: string, callback: ReadCallback) {
    const load = wordFileLoader(language, namespace);
    // A language without this area's file shows the English words, which the locale check reports.
    if (load === undefined) {
      callback(null, {});
      return;
    }
    load().then(
      (words) => { callback(null, words); },
      (error: unknown) => { callback(error instanceof Error ? error : new Error(String(error)), null); },
    );
  },
};

export const i18n = i18next.createInstance();

void i18n
  .use(wordFilesBackend)
  .use(initReactI18next)
  .init({
    lng: SOURCE_LANGUAGE,
    fallbackLng: SOURCE_LANGUAGE,
    defaultNS: NAMESPACES.common,
    ns: [NAMESPACES.common],
    interpolation: { escapeValue: false },
    react: { useSuspense: true },
  });
