/** How a language is written; it picks the font, the line height and the size step. */
export const SCRIPTS = ["latin", "cyrillic", "arabic", "devanagari", "japanese", "chinese"] as const;
export type Script = (typeof SCRIPTS)[number];

export interface LanguageMeta {
  readonly name: string;
  readonly dir: "ltr" | "rtl";
  readonly script: Script;
}

export interface Language extends LanguageMeta {
  readonly code: string;
}

export const SOURCE_LANGUAGE = "en";
const FOLDER_PATTERN = /\/locales\/([^/]+)\/[^/]+\.json$/;

export const codeOfLocalePath = (path: string): string | undefined => FOLDER_PATTERN.exec(path)?.[1];

const isMeta = (value: unknown): value is LanguageMeta =>
  typeof value === "object" &&
  value !== null &&
  "name" in value &&
  typeof value.name === "string" &&
  "dir" in value &&
  (value.dir === "ltr" || value.dir === "rtl") &&
  "script" in value &&
  (SCRIPTS as readonly unknown[]).includes(value.script);

/** English first, as the language the app is written in; the rest by code. */
const sourceFirst = (a: Language, b: Language): number => {
  if (a.code === SOURCE_LANGUAGE) return -1;
  if (b.code === SOURCE_LANGUAGE) return 1;
  return a.code.localeCompare(b.code);
};

/**
 * Every language the app has, one per folder under `locales/`, named in its own words by its
 * `common.json`. A folder whose `common.json` does not describe it is an error, named.
 */
export const languagesFrom = (metaByPath: Readonly<Record<string, unknown>>): Language[] => {
  const languages: Language[] = [];
  for (const [path, meta] of Object.entries(metaByPath)) {
    const code = codeOfLocalePath(path);
    if (code === undefined) continue;
    if (!isMeta(meta)) throw new Error(`${path} needs a "language" entry with name, dir (ltr or rtl) and script`);
    languages.push({ code, ...meta });
  }
  return languages.sort(sourceFirst);
};

/** The best of the app's languages for the browser's list: exact, then by base language, else English. */
export const matchLanguage = (wanted: readonly string[], available: readonly Language[]): string => {
  const codes = new Set(available.map((language) => language.code));
  for (const tag of wanted) {
    if (codes.has(tag)) return tag;
    const base = tag.split("-")[0];
    if (base !== undefined && codes.has(base)) return base;
  }
  return SOURCE_LANGUAGE;
};

const META = import.meta.glob<unknown>("../locales/*/common.json", { eager: true, import: "language" });

export const LANGUAGES: readonly Language[] = languagesFrom(META);

export const languageOf = (code: string): Language => {
  const found = LANGUAGES.find((language) => language.code === code) ?? LANGUAGES.find((language) => language.code === SOURCE_LANGUAGE);
  if (found === undefined) throw new Error(`no language "${code}" and no ${SOURCE_LANGUAGE} folder to fall back to`);
  return found;
};
