import { describe, expect, it } from "vitest";
import { languagesFrom, matchLanguage } from "./languages";

const meta = (name: string, dir: "ltr" | "rtl", script: string) => ({ name, dir, script });

describe("languages", () => {
  it("finds one language per folder, English first, so a copied folder joins with no code change", () => {
    const languages = languagesFrom({
      "../locales/ru/common.json": meta("Русский", "ltr", "cyrillic"),
      "../locales/en/common.json": meta("English", "ltr", "latin"),
      "../locales/ar/common.json": meta("العربية", "rtl", "arabic"),
      "../locales/xx/common.json": meta("English", "ltr", "latin"),
    });
    expect(languages.map((language) => language.code)).toEqual(["en", "ar", "ru", "xx"]);
  });

  it("names a folder whose common.json does not describe its language", () => {
    expect(() => languagesFrom({ "../locales/fr/common.json": { name: "Français" } })).toThrow(/locales\/fr\/common.json/);
  });

  it("matches the browser's languages exactly, then by base, else English", () => {
    const available = languagesFrom({
      "../locales/en/common.json": meta("English", "ltr", "latin"),
      "../locales/zh/common.json": meta("中文", "ltr", "chinese"),
    });
    expect(matchLanguage(["zh-CN", "en"], available)).toBe("zh");
    expect(matchLanguage(["de-DE"], available)).toBe("en");
  });
});
