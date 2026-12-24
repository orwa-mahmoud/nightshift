import type { FiledShift } from "@contracts/history";
import { SHIFT_PLACES } from "@contracts/shifts";
import { describe, expect, it } from "vitest";
import { emptyShift } from "../../../test/shift";
import { archiveRows } from "./archive";

const filed = (id: string, filedOn: string | null, orderedOn: string) => emptyShift(id, { place: SHIFT_PLACES.filed, archive: id, filedOn, orderedOn });
const entry = (folder: string, records: string | null, duration: string | null = null): FiledShift => ({
  folder, records, title: `The ${folder} shift`, version: null, objective: null, contracts: null, verification: null, sources: null, limits: null, hostLine: null, host: null, shiftId: null, workTarget: null, branch: null, base: null, outcome: null, evidence: null, commits: null, duration, usage: null, ending: null, openItems: null, earlier: null, recordGaps: null,
});

describe("the Archive's list", () => {
  it("has every filed shift once, the newest first, also one only the index still names", () => {
    const rows = archiveRows(
      [filed("lamp", "2026-12-01", "2026-12-01"), filed("door", "2026-12-13", "2026-12-13")],
      // The first was filed under another name, the second lost its records, the third names its day only in its span.
      [entry("2026-12-01", "lamp"), entry("2026-12-05", null), entry("window", null, "2026-12-09T20:00:00Z → 2026-12-10T04:00:00Z")],
    );
    expect(rows.map((row) => [row.title, row.orderedOn, row.shift !== null])).toEqual([
      ["door", "2026-12-13", true],
      ["The window shift", "2026-12-10", false],
      ["The 2026-12-05 shift", "2026-12-05", false],
      ["lamp", "2026-12-01", true],
    ]);
  });

  it("gives no other day as the day a shift was archived, and still orders it by that day", () => {
    const rows = archiveRows([filed("known", "2026-12-24", "2026-12-24"), filed("2026-12-15-older", null, "2026-12-15")], [entry("2026-12-20", null)]);
    expect(rows.map((row) => [row.key.split(" ").at(1) ?? row.key, row.archivedOn])).toEqual([["known", "2026-12-24"], ["2026-12-20", null], ["2026-12-15-older", null]]);
  });

  it("has a row for each shift of one day's folder whose records are gone", () => {
    const rows = archiveRows([], [{ ...entry("2026-08-01", null), title: "First", shiftId: "cc11" }, { ...entry("2026-08-01", null), title: "Second" }]);
    expect(new Set(rows.map((row) => row.key)).size).toBe(2);
  });
});
