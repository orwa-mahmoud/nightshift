import { describe, expect, it } from "vitest";
import { formatDateTime, formatDuration, formatNumber } from "./format";

const EASTERN_ARABIC_DIGITS = /[٠-٩۰-۹]/;

describe("formats", () => {
  it("writes Arabic numbers, dates and durations with the digits 0–9", () => {
    expect(formatNumber("ar", 1234567)).not.toMatch(EASTERN_ARABIC_DIGITS);
    expect(formatNumber("ar", 1234567)).toMatch(/1.?234.?567/);
    expect(formatDateTime("ar", "2026-12-06T04:31:00Z")).not.toMatch(EASTERN_ARABIC_DIGITS);
    expect(formatDuration("ar", 95 * 60_000)).not.toMatch(EASTERN_ARABIC_DIGITS);
  });

  it("uses the language's own words around the numbers", () => {
    expect(formatDuration("en", 95 * 60_000)).toBe("1 hr 35 min");
    expect(formatDateTime("ru", "2026-12-06T04:31:00Z")).toMatch(/дек/);
  });
});
