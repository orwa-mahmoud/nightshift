import { describe, expect, it } from "vitest";
import { formatBytes, formatCalendarDate, formatDateTime, formatDuration, formatExactDuration, formatMemory, formatNames, formatNumber, formatShortDateTime, parseRecordTime } from "./format";

const EASTERN_ARABIC_DIGITS = /[٠-٩۰-۹]/;

describe("formats", () => {
  it("writes Arabic numbers, dates and durations with the digits 0–9", () => {
    expect(formatNumber("ar", 1234567)).not.toMatch(EASTERN_ARABIC_DIGITS);
    expect(formatNumber("ar", 1234567)).toMatch(/1.?234.?567/);
    expect(formatDateTime("ar", "2026-12-06T04:31:00Z")).not.toMatch(EASTERN_ARABIC_DIGITS);
    expect(formatDuration("ar", 95 * 60_000)).not.toMatch(EASTERN_ARABIC_DIGITS);
  });

  it("puts the language's own comma between names, so no two run together", () => {
    expect(["en", "ru", "hi", "ar", "zh", "ja"].map((language) => formatNames(language, ["Bash", "Edit", 3]))).toEqual(["Bash, Edit, 3", "Bash, Edit, 3", "Bash, Edit, 3", "Bash، Edit، 3", "Bash、Edit、3", "Bash、Edit、3"]);
  });

  it("uses the language's own words around the numbers", () => {
    expect(formatDuration("en", 95 * 60_000)).toBe("1 hr 35 min");
    expect(formatDuration("en", 41_000)).toBe("41 sec");
    expect(formatDateTime("ru", "2026-12-06T04:31:00Z")).toMatch(/дек/);
    // One a person wrote by hand is shown as it is, and takes no page down.
    expect(formatDateTime("en", "last spring")).toBe("last spring");
  });

  it("says a limit a person set to the second", () => {
    expect([90, 3600, 5445, 45].map((seconds) => formatExactDuration("en", seconds * 1000))).toEqual(["1 min 30 sec", "1 hr 0 min", "1 hr 30 min 45 sec", "45 sec"]);
  });

  it("leaves the year out of a short moment only while it is this year's", () => {
    const now = new Date("2026-12-27T12:00:00Z");
    expect(formatShortDateTime("en", "2026-06-06T12:31:00Z", now)).not.toMatch(/2026/);
    expect(formatShortDateTime("en", "2025-06-06T12:31:00Z", now)).toMatch(/2025/);
  });

  it("shows a day the calendar does not have as it was written", () => {
    expect(formatCalendarDate("en", "2026-13-01")).toBe("2026-13-01");
    expect(formatDateTime("en", "2026-13-01")).toBe("2026-13-01");
  });

  it("reads a record's local time with its offset as the instant it names", () => {
    expect(parseRecordTime("2026-12-01 22:10 (UTC+04:00)").toISOString()).toBe("2026-12-01T18:10:00.000Z");
    expect(parseRecordTime("2026-12-01 22:10:30 (UTC-05:00)").toISOString()).toBe("2026-12-02T03:10:30.000Z");
    expect(parseRecordTime("2026-11-18T02:00:00Z").toISOString()).toBe("2026-11-18T02:00:00.000Z");
  });

  it("counts single bytes in the plural the language uses, and larger sizes in their short unit", () => {
    expect(formatBytes("en", 0)).toBe("0 bytes");
    expect(formatBytes("en", 1)).toBe("1 byte");
    expect(formatBytes("en", 2_400_000)).toMatch(/^2\.4 MB$/);
  });

  it("writes a computer's memory as it is sold, while a file of the same size reads in thousands", () => {
    expect(formatMemory("en", 16 * 1024 ** 3)).toBe("16 GB");
    expect(formatMemory("en", 1000 * 1024 ** 2)).toBe("1,000 MB");
    expect(formatBytes("en", 16 * 1024 ** 3)).toBe("17.2 GB");
  });
});
