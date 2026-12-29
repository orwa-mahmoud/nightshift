import { Paper } from "@mantine/core";
import type { ReactNode } from "react";
import surfaces from "./surfaces.module.css";

/** A few words or one control that stand on the page itself, on a small panel of their own, so they read on any background. */
export const OnPage = ({ children }: Readonly<{ children: ReactNode }>) => (
  <Paper w="fit-content" maw="100%" px="sm" py={8} className={surfaces.glass}>
    {children}
  </Paper>
);
