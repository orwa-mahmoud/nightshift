import { Box, type BoxProps } from "@mantine/core";
import type { ReactNode } from "react";
import classes from "./inset.module.css";

/** A part that stands apart inside a card or a panel, by a line along its start: a card is never drawn inside another one. */
export const Inset = ({ children, ...look }: Readonly<BoxProps & { children: ReactNode; [data: `data-${string}`]: string | number | boolean | undefined }>) => (
  <Box className={classes.inset} {...look}>
    {children}
  </Box>
);
