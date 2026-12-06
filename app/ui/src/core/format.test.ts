import { describe, expect, it } from "vitest";
import { formatDateTime, formatDuration, formatNumber, formatSpan, parseRecordTime } from "./format";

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

  it("reads a record's local time with its offset as the instant it names", () => {
    expect(parseRecordTime("2026-12-01 22:10 (UTC+04:00)").toISOString()).toBe("2026-12-01T18:10:00.000Z");
    expect(parseRecordTime("2026-12-01 22:10:30 (UTC-05:00)").toISOString()).toBe("2026-12-02T03:10:30.000Z");
    expect(parseRecordTime("2026-11-18T02:00:00Z").toISOString()).toBe("2026-11-18T02:00:00.000Z");
  });

  it("formats each time of a span and leaves other text as written", () => {
    const start = formatDateTime("en", "2026-11-18T02:00:00Z");
    const end = formatDateTime("en", "2026-11-18T04:20:00Z");
    expect(formatSpan("en", "2026-11-18T02:00:00Z → 2026-11-18T04:20:00Z")).toBe(`${start} → ${end}`);
    expect(formatSpan("en", "about two hours")).toBe("about two hours");
  });
});
