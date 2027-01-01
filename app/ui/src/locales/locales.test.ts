import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { hasLocale, loadLabels } from "@adapttable/i18n";
import { i18n } from "@core/i18n";
import { afterAll, describe, expect, it } from "vitest";

const LOCALES = import.meta.dirname;
const SOURCE = "en";
const PLURAL_SUFFIX = /_(zero|one|two|few|many|other)$/;
const SOURCE_CODE = join(import.meta.dirname, "..");
const EASTERN_ARABIC_DIGITS = /[٠-٩۰-۹]/;
/** Plural forms `Intl.PluralRules` uses for each language the app ships. */
const PLURAL_FORMS: Readonly<Record<string, readonly string[]>> = {
  ar: ["zero", "one", "two", "few", "many", "other"],
  ru: ["one", "few", "many", "other"],
  hi: ["one", "other"],
  zh: ["other"],
  ja: ["other"],
};
const LANGUAGE_META: Readonly<Record<string, { name: string; dir: "ltr" | "rtl"; script: string }>> = {
  en: { name: "English", dir: "ltr", script: "latin" },
  ar: { name: "العربية", dir: "rtl", script: "arabic" },
  zh: { name: "简体中文", dir: "ltr", script: "chinese" },
  ja: { name: "日本語", dir: "ltr", script: "japanese" },
  hi: { name: "हिन्दी", dir: "ltr", script: "devanagari" },
  ru: { name: "Русский", dir: "ltr", script: "cyrillic" },
};
/** Names and unit symbols that are written alike in every language. */
const SAME_EVERYWHERE = new Set(["Nightshift", "Claude Code", "Codex", "Cursor", "Antigravity", "MB", "GB"]);

const flatten = (value: unknown, prefix = ""): string[] =>
  typeof value === "object" && value !== null && !Array.isArray(value)
    ? Object.entries(value).flatMap(([key, inner]) => flatten(inner, prefix === "" ? key : `${prefix}.${key}`))
    : [prefix];

/** A key and its plural forms are one key. */
const baseKey = (key: string): string => key.replace(PLURAL_SUFFIX, "");

const keysOf = (language: string, file: string): Set<string> => {
  const path = join(LOCALES, language, file);
  return new Set(flatten(JSON.parse(readFileSync(path, "utf8"))).filter((key) => key !== "language" && !key.startsWith("language.")).map(baseKey));
};

const stringsOf = (language: string, file: string): Map<string, string> => {
  const collect = (value: unknown, prefix: string, into: Map<string, string>): void => {
    if (typeof value === "string") into.set(prefix, value);
    else if (typeof value === "object" && value !== null && !Array.isArray(value)) {
      for (const [key, inner] of Object.entries(value)) collect(inner, prefix === "" ? key : `${prefix}.${key}`, into);
    }
  };
  const into = new Map<string, string>();
  collect(JSON.parse(readFileSync(join(LOCALES, language, file), "utf8")), "", into);
  return into;
};

const languages = readdirSync(LOCALES, { withFileTypes: true })
  .filter((entry) => entry.isDirectory())
  .map((entry) => entry.name);
const files = readdirSync(join(LOCALES, SOURCE)).filter((name) => name.endsWith(".json"));

/** Every word the screens' code names a key by: what follows a dot, a colon or an opening quote. */
const namedInCode = (): ReadonlySet<string> => {
  const named = new Set<string>();
  const read = (folder: string): void => {
    for (const entry of readdirSync(folder, { withFileTypes: true })) {
      const path = join(folder, entry.name);
      if (entry.isDirectory()) {
        if (entry.name !== "locales") read(path);
      } else if (/\.(ts|tsx)$/.test(entry.name) && !entry.name.endsWith(".test.ts")) {
        for (const [, word] of readFileSync(path, "utf8").matchAll(/[.:"'`]([\w-]+)/g)) if (word !== undefined) named.add(word);
      }
    }
  };
  read(SOURCE_CODE);
  return named;
};

describe("locale files", () => {
  // Unused English keys are a warning, never a failure: a key may be read through a built name.
  afterAll(() => {
    const named = namedInCode();
    const unused = files.flatMap((file) => [...keysOf(SOURCE, file)].filter((key) => !named.has(key.split(".").slice(-1)[0] ?? key)).map((key) => `${file}: ${key}`));
    if (unused.length > 0) console.warn(`English keys no code uses:\n  ${unused.join("\n  ")}`);
  });

  it.each(languages.filter((language) => language !== SOURCE))("%s has every English key and no other", (language) => {
    const problems: string[] = [];
    for (const file of files) {
      const english = keysOf(SOURCE, file);
      let translated: Set<string>;
      try {
        translated = keysOf(language, file);
      } catch {
        problems.push(`${language}/${file}: missing file`);
        continue;
      }
      for (const key of english) if (!translated.has(key)) problems.push(`${language}/${file}: missing ${key}`);
      for (const key of translated) if (!english.has(key)) problems.push(`${language}/${file}: extra ${key}`);
    }
    expect(problems).toEqual([]);
  });

  it("every language file describes its language", () => {
    for (const language of languages) {
      const common = JSON.parse(readFileSync(join(LOCALES, language, "common.json"), "utf8")) as { language?: unknown };
      const expected = LANGUAGE_META[language];
      if (expected === undefined) {
        const shape: Record<string, unknown> = { name: expect.any(String), dir: expect.stringMatching(/^(ltr|rtl)$/), script: expect.stringMatching(/^(latin|cyrillic|arabic|devanagari|japanese|chinese)$/) };
        expect(common.language, `${language}/common.json`).toMatchObject(shape);
      } else {
        expect(common.language, `${language}/common.json`).toEqual(expected);
      }
    }
  });

  it.each(Object.keys(PLURAL_FORMS))("%s carries every plural form that language uses", (language) => {
    const forms = PLURAL_FORMS[language] ?? [];
    const problems: string[] = [];
    for (const file of files) {
      const bases = new Set(flatten(JSON.parse(readFileSync(join(LOCALES, SOURCE, file), "utf8"))).filter((key) => PLURAL_SUFFIX.test(key)).map((key) => key.replace(PLURAL_SUFFIX, "")));
      const translated = new Set(flatten(JSON.parse(readFileSync(join(LOCALES, language, file), "utf8"))));
      for (const base of bases) for (const form of forms) if (!translated.has(`${base}_${form}`)) problems.push(`${language}/${file}: missing ${base}_${form}`);
    }
    expect(problems).toEqual([]);
  });

  it.each(languages.filter((language) => language !== SOURCE))("%s does not leave an English sentence in place", (language) => {
    const problems: string[] = [];
    const allowed = (text: string): boolean => {
      if (SAME_EVERYWHERE.has(text)) return true;
      const rest = text.replace(/\{\{[^}]+\}\}/g, "").replace(/[\s.,:·×()—–\-/?!؛،。、]+/g, "");
      return rest === "" || SAME_EVERYWHERE.has(rest);
    };
    for (const file of files) {
      const english = stringsOf(SOURCE, file);
      const translated = stringsOf(language, file);
      for (const [key, text] of translated) {
        if (key === "language" || key.startsWith("language.")) continue;
        const same = english.get(key);
        if (same === text && !allowed(text)) problems.push(`${language}/${file}: ${key} is still English`);
      }
    }
    expect(problems).toEqual([]);
  });

  it("loads the tables' own words for every shipped language", async () => {
    const english = await loadLabels(SOURCE);
    for (const language of Object.keys(LANGUAGE_META)) {
      expect(hasLocale(language)).toBe(true);
      const labels = await loadLabels(language);
      expect(labels?.search, language).toEqual(expect.any(String));
      if (language !== SOURCE) expect(labels?.search).not.toBe(english?.search);
    }
  });

  it("picks Arabic and Russian plural forms and keeps the digits 0–9", async () => {
    await i18n.loadNamespaces("agents");
    await i18n.changeLanguage("ar");
    const arabic = (count: number) => i18n.t("models.count", { ns: "agents", count });
    expect(arabic(0)).toBe("لا نماذج");
    expect(arabic(1)).toBe("نموذج واحد");
    expect(arabic(2)).toBe("نموذجان");
    expect(arabic(3)).toBe("3 نماذج");
    expect(arabic(11)).toBe("11 نموذجًا");
    expect(arabic(100)).toBe("100 نموذج");
    for (const count of [0, 1, 2, 3, 11, 100]) expect(arabic(count)).not.toMatch(EASTERN_ARABIC_DIGITS);
    await i18n.changeLanguage("ru");
    const russian = (count: number) => i18n.t("models.count", { ns: "agents", count });
    expect(russian(1)).toBe("1 модель");
    expect(russian(2)).toBe("2 модели");
    expect(russian(5)).toBe("5 моделей");
    expect(russian(1.5)).toBe("1.5 модели");
    await i18n.changeLanguage("zh");
    expect(i18n.t("models.count", { ns: "agents", count: 1 })).toBe("1 个模型");
    await i18n.changeLanguage(SOURCE);
  });

});
