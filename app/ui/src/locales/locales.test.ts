import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { afterAll, describe, expect, it } from "vitest";

const LOCALES = fileURLToPath(new URL(".", import.meta.url));
const SOURCE = "en";
const PLURAL_SUFFIX = /_(zero|one|two|few|many|other)$/;
const SOURCE_CODE = fileURLToPath(new URL("..", import.meta.url));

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

const languages = readdirSync(LOCALES, { withFileTypes: true })
  .filter((entry) => entry.isDirectory())
  .map((entry) => entry.name);
const files = readdirSync(join(LOCALES, SOURCE)).filter((name) => name.endsWith(".json"));

const sourceText = (): string => {
  const read = (folder: string): string =>
    readdirSync(folder, { withFileTypes: true })
      .map((entry) => {
        const path = join(folder, entry.name);
        if (entry.isDirectory()) return entry.name === "locales" ? "" : read(path);
        return /\.(ts|tsx)$/.test(entry.name) && !entry.name.endsWith(".test.ts") ? readFileSync(path, "utf8") : "";
      })
      .join("\n");
  return read(SOURCE_CODE);
};

describe("locale files", () => {
  // Unused English keys are a warning, never a failure: a key may be read through a built name.
  afterAll(() => {
    const code = sourceText();
    const unused = files.flatMap((file) =>
      [...keysOf(SOURCE, file)]
        .filter((key) => {
          const last = key.split(".").slice(-1)[0] ?? key;
          return !code.includes(key) && !code.includes(`.${last}`) && !code.includes(`"${last}`);
        })
        .map((key) => `${file}: ${key}`),
    );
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
      expect(common.language, `${language}/common.json`).toMatchObject({ name: expect.any(String), dir: expect.stringMatching(/^(ltr|rtl)$/) });
    }
  });

});
