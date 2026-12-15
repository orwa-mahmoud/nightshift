import { describe, expect, it } from "vitest";
import { formatDateRange, formatDateTime } from "./format";
import { formatSpan } from "./span";

const range = (start: string, end: string) => formatDateRange("en", start, end);

describe("the times in a record's words", () => {
  it("shows a span as one range, whichever way the record wrote its times, and keeps the words after it", () => {
    const expected = range("2026-10-21T21:31:13Z", "2026-10-21T23:40:33Z");
    expect(formatSpan("en", "2026-10-21T21:31:13Z → 2026-10-21T23:40:33Z")).toBe(expected);
    expect(formatSpan("en", "2026-10-22 01:31:13 → 2026-10-22 03:40:33 (UTC+04:00)")).toBe(expected);
    expect(formatSpan("en", "2026-10-22 01:31:13 → 03:40:33 (UTC+04:00), about 2 h 09 m")).toBe(`${expected}, about 2 h 09 m`);
    expect(formatSpan("en", "2026-10-21T21:31:13Z → 2026-10-22 03:40:33 (UTC+04:00)")).toBe(expected);
    expect(formatSpan("en", "2026-10-21T21:31:13Z → 23:40:33Z; 2h working")).toBe(`${expected}; 2h working`);
  });

  it("takes an end earlier in the day than its start as the next day", () => {
    expect(formatSpan("en", "2026-11-18 23:50 → 01:10 (UTC+04:00)")).toBe(range("2026-11-18T19:50:00Z", "2026-11-18T21:10:00Z"));
  });

  it("reads a time with no zone by the clock it was written from, and a day as a day", () => {
    expect(formatSpan("en", "2026-09-12 17:55 → 2026-09-14 04:10 across several armed sessions")).toBe(`${formatDateRange("en", "2026-09-12T17:55:00Z", "2026-09-14T04:10:00Z", "UTC")} across several armed sessions`);
    expect(formatSpan("en", "2026-10-14 → 2026-10-15 (UTC+04:00)")).toBe("Oct 14, 2026 – Oct 15, 2026");
  });

  it("shows a lone time too, and leaves words and file names that name none as written", () => {
    const started = formatDateTime("en", "2026-12-12T03:46:00+04:00");
    expect(formatSpan("en", "2026-12-12 03:46 → unavailable (UTC+04:00)")).toBe(`${started} → unavailable`);
    expect(formatSpan("en", "until 2026-12-12 03:46 (UTC+04:00); filed 2026-12-12")).toBe(`until ${started}; filed Dec 12, 2026`);
    expect(formatSpan("en", "unavailable; 3h 3m working per receipts index")).toBe("unavailable; 3h 3m working per receipts index");
    expect(formatSpan("en", "See receipts/audit-2026-10-01.md")).toBe("See receipts/audit-2026-10-01.md");
  });
});
