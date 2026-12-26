import { Table, UnstyledButton } from "@mantine/core";
import { IconChevronDown, IconChevronUp, IconSelector } from "@tabler/icons-react";
import type { ReactNode } from "react";
import { SORT_ASCENDING } from "./row-order";
import classes from "./sort-head.module.css";
import type { SortedHead } from "./use-row-order";

const ICON = 14;
const WAYS = { asc: "ascending", desc: "descending" } as const;

const Way = ({ direction }: Readonly<Pick<SortedHead, "direction">>) => {
  if (direction === null) return <IconSelector size={ICON} />;
  return direction === SORT_ASCENDING ? <IconChevronUp size={ICON} /> : <IconChevronDown size={ICON} />;
};

interface Props {
  readonly head: SortedHead;
  /** The table is not one of Mantine's, so its head is a plain cell. */
  readonly plain?: boolean;
  readonly className?: string | undefined;
  /** The column's figures sit at the end of their cells, and so does its name. */
  readonly atEnd?: boolean;
  readonly children: ReactNode;
}

/** The head of a column a table can be sorted by, as the lists draw theirs: its name is a button, with a mark for which way it is sorted. */
export const SortHead = ({ head: { direction, onPress }, plain = false, className, atEnd = false, children }: Readonly<Props>) => {
  const Cell = plain ? "th" : Table.Th;
  return (
    <Cell scope="col" {...(className === undefined ? {} : { className })} {...(atEnd ? { style: { textAlign: "end" } } : {})} aria-sort={direction === null ? "none" : WAYS[direction]}>
      <UnstyledButton className={classes.head} onClick={onPress}>
        {children}
        <Way direction={direction} />
      </UnstyledButton>
    </Cell>
  );
};
