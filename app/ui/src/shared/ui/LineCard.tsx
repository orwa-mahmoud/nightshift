import { classNames } from "@core/class-names";
import { Button, Paper, Text } from "@mantine/core";
import type { Icon } from "@tabler/icons-react";
import type { ReactNode } from "react";
import classes from "./line-card.module.css";
import surfaces from "./surfaces.module.css";

/** A part of a page as one low line over its full width: what it is, what there is to know about it, and the button that opens the whole of it in a dialog. */
export const LineCard = ({ icon: Mark, color, title, action, about, onOpen, children, ...data }: Readonly<{
  icon: Icon;
  /** The colour of its icon, for a line that asks for attention. */
  color?: string;
  title: string;
  /** What its button says. */
  action: string;
  /** What its button opens, for who hears the button alone. */
  about?: string;
  onOpen: () => void;
  children: ReactNode;
  "data-testid"?: string;
  "data-terms"?: string;
}>) => (
  <Paper className={classNames(classes.card, surfaces.glass)} data-panel {...data}>
    <Mark size={16} style={{ flex: "none" }} {...(color === undefined ? {} : { color })} aria-hidden />
    <div className={classes.says}>
      <Text component="h2" size="sm" fw={600} m={0}>{title}</Text>
      {children}
    </div>
    <Button size="compact-sm" variant="light" aria-haspopup="dialog" {...(about === undefined ? {} : { "aria-label": `${action}: ${about}` })} onClick={onOpen}>
      {action}
    </Button>
  </Paper>
);
