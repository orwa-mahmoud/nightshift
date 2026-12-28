import { Group, type GroupProps } from "@mantine/core";
import type { ReactNode } from "react";
import classes from "./dialog-footer.module.css";

/** The end of a window: its buttons, in view however long the window is, and above them what the person needs beside them, such as why the last try failed. What else can be pressed stands `below`. */
export const DialogFooter = ({ note, below, justify = "flex-end", children }: Readonly<{ note?: ReactNode; below?: ReactNode; justify?: GroupProps["justify"]; children: ReactNode }>) => (
  <div className={classes.footer} data-testid="dialog-footer">
    <div className={classes.note}>{note}</div>
    <Group justify={justify} gap="xs">
      {children}
    </Group>
    {below}
  </div>
);
