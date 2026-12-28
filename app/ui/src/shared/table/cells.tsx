import { Text } from "@mantine/core";
import type { ReactNode } from "react";
import { InlineText } from "../markdown/InlineText";

/** The least room the words that name a row take in a table that stands beside a shift's side panel, in pixels. */
export const NAME_WIDTH = 168;

/** A cell of a record's own words, on two lines at most. */
export const wordsCell = <TRow,>(read: (row: TRow) => string, minWidth?: number) => (row: TRow): ReactNode => (
  <Text size="sm" lineClamp={2} {...(minWidth === undefined ? {} : { miw: minWidth })}>
    <InlineText text={read(row)} />
  </Text>
);

/** The room a date needs to keep whole, its time under it, in pixels. */
const MOMENT_WIDTH = 104;

/** A cell of a date and its time: on one line where the table has the room, else the time under the date. */
export const momentCell = <TRow,>(read: (row: TRow) => string) => (row: TRow): ReactNode => (
  <Text size="sm" miw={MOMENT_WIDTH} style={{ textWrap: "balance" }}>
    {read(row)}
  </Text>
);

/** A cell that stays on one line, such as a length of time; one that is `quiet` steps back from the figures beside it. */
export const lineCell = <TRow,>(read: (row: TRow) => string, quiet?: (row: TRow) => boolean) => (row: TRow): ReactNode => (
  <Text size="sm" {...(quiet?.(row) === true ? { c: "dimmed" } : {})} style={{ whiteSpace: "nowrap" }}>
    {read(row)}
  </Text>
);
