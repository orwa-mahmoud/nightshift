import { beforeAll, describe, expect, it } from "vitest";
import { NAMESPACES } from "@core/constants";
import { i18n } from "@core/i18n";
import { DAY_MS, MINUTE_MS, SECOND_MS } from "@core/time";
import { type EnergyWords, energyWords } from "./energy-words";

describe("the words on a dispenser", () => {
  let words: EnergyWords;
  beforeAll(async () => {
    await i18n.loadNamespaces(NAMESPACES.shifts);
    words = energyWords(i18n.getFixedT("en", NAMESPACES.shifts), "en");
  });

  it("never reads as no time left while some is", () => {
    expect(words.resetsIn(20 * SECOND_MS)).toBe(words.resetsIn(MINUTE_MS));
    expect(words.resetsIn(20 * SECOND_MS)).toContain("1");
  });

  it("counts a long wait in days", () => {
    expect(words.resetsIn(6 * DAY_MS + 5 * 60 * MINUTE_MS)).toMatch(/6\D+5/);
    expect(words.resetsIn(DAY_MS - 20 * SECOND_MS)).toMatch(/1\D+0/);
  });
});
