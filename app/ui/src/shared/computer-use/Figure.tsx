import { scaledText, TYPE_SCALE } from "@core/theme";
import { Text } from "@mantine/core";
import type { ReactNode } from "react";
import classes from "./figure.module.css";

/** Figures side by side, two in a row. */
export const Figures = ({ children }: Readonly<{ children: ReactNode }>) => <dl className={classes.figures}>{children}</dl>;

interface Props {
  readonly label: string;
  readonly words: string;
  readonly unread: boolean;
  /** The figure the eye should meet first. */
  readonly leads?: boolean;
}

/** One figure under what it is. */
export const Figure = ({ label, words, unread, leads = false }: Props) => (
  <div>
    <Text component="dt" size="xs" c="dimmed">
      {label}
    </Text>
    <Text component="dd" fw={leads ? 600 : 500} className={classes.value} {...(unread ? { size: "sm", c: "dimmed" } : { fz: scaledText(leads ? TYPE_SCALE.heading : TYPE_SCALE.reading) })}>
      {words}
    </Text>
  </div>
);
