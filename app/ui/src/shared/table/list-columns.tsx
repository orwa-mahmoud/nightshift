import type { ColumnInput } from "@adapttable/mantine";
import { formatDateTime, parseRecordTime } from "@core/format";
import { type ReactNode, useMemo } from "react";
import { useTranslation } from "react-i18next";
import { momentCell } from "./cells";

const CREATED_COLUMN = "created";
const UPDATED_COLUMN = "updated";

/** The columns of a list's times, which a sort starts with the newest first on every page. */
export const TIME_COLUMNS: readonly string[] = [CREATED_COLUMN, UPDATED_COLUMN];

/** A time as a record or the server writes it; nothing when it is not known. */
type RecordTime = string | null | undefined;

/** What a time is sorted by, whichever way it was written; null for one not known, which comes last. */
const momentValue = (time: RecordTime): number | null => {
  if (time === null || time === undefined || time === "") return null;
  const at = parseRecordTime(time).getTime();
  return Number.isNaN(at) ? null : at;
};

/** How a row's time is read, and how its cell looks when it is not the date with the hour. */
interface TimeOf<TRow> {
  readonly at: (row: TRow) => RecordTime;
  readonly cell?: (row: TRow) => ReactNode;
}

/** The columns that lists of different things share, under the same words on every page. */
export interface ListColumns {
  /** The heading of the column that names a row, whatever the row is. */
  readonly name: string;
  readonly created: <TRow>(time: TimeOf<TRow>) => ColumnInput<TRow>;
  readonly updated: <TRow>(time: TimeOf<TRow>) => ColumnInput<TRow>;
}

/** Makes the column of one of a row's times, for a list of anything. */
const timeColumn = (language: string, key: string, header: string) => <TRow,>({ at, cell }: TimeOf<TRow>): ColumnInput<TRow> => ({
  key,
  header,
  sortable: true,
  sortValue: (row) => momentValue(at(row)),
  accessor: cell ?? momentCell((row: TRow) => (momentValue(at(row)) === null ? "" : formatDateTime(language, at(row) ?? ""))),
});

export const useListColumns = (): ListColumns => {
  const { t, i18n } = useTranslation();
  const language = i18n.language;
  return useMemo(
    () => ({
      name: t("columns.name"),
      created: timeColumn(language, CREATED_COLUMN, t("columns.created")),
      updated: timeColumn(language, UPDATED_COLUMN, t("columns.updated")),
    }),
    [t, language],
  );
};
