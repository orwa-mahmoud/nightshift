import { Text } from "@mantine/core";
import type { ReactNode } from "react";
import { InlineText } from "../markdown/InlineText";

/** A cell of a record's own words, on two lines at most. */
export const wordsCell = <TRow,>(read: (row: TRow) => string, minWidth?: number) => (row: TRow): ReactNode => (
  <Text size="sm" lineClamp={2} {...(minWidth === undefined ? {} : { miw: minWidth })}>
    <InlineText text={read(row)} />
  </Text>
);

/** A cell that stays on one line, such as a time. */
export const lineCell = <TRow,>(read: (row: TRow) => string) => (row: TRow): ReactNode => (
  <Text size="sm" style={{ whiteSpace: "nowrap" }}>
    {read(row)}
  </Text>
);
