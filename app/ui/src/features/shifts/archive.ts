import type { FiledShift } from "@contracts/history";
import type { ShiftSummary } from "@contracts/shifts";

/** One filed shift in the Archive: with its own records, or with the history index's entry alone. */
export interface ArchiveRow {
  readonly key: string;
  readonly title: string;
  /** The day it was filed or ended, as YYYY-MM-DD; null when nothing says. */
  readonly day: string | null;
  readonly shift: ShiftSummary | null;
  readonly entry: FiledShift | null;
  /** Its items, so the list can be searched by what a shift did. */
  readonly items: string;
}

const DAY = /\d{4}-\d{2}-\d{2}/;
/** The day an entry names: its folder's, else the last one its span gives. */
const dayOf = (entry: FiledShift): string | null => DAY.exec(entry.folder)?.[0] ?? (entry.duration ?? "").match(new RegExp(DAY, "g"))?.at(-1) ?? null;

/** Every filed shift once, the newest first: those whose records are there, then the index entries of those whose records are gone. */
export const archiveRows = (filed: readonly ShiftSummary[], entries: readonly FiledShift[]): ArchiveRow[] =>
  [
    ...filed.map((shift): ArchiveRow => ({ key: shift.id, title: shift.title, day: shift.filedOn, shift, entry: entries.find((entry) => entry.records === shift.id) ?? null, items: shift.itemTitles.join(" · ") })),
    ...entries.filter((entry) => entry.records === null).map((entry): ArchiveRow => ({ key: ["entry", entry.folder, entry.shiftId ?? entry.title].join(" "), title: entry.title, day: dayOf(entry), shift: null, entry, items: entry.objective ?? "" })),
  ].sort((left, right) => (right.day ?? "").localeCompare(left.day ?? "") || right.key.localeCompare(left.key));
