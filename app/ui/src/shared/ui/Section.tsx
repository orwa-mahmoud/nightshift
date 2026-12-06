import { classNames } from "@core/class-names";
import { Paper, Text } from "@mantine/core";
import type { ReactNode } from "react";
import page from "./page.module.css";
import surfaces from "./surfaces.module.css";

/** A titled part of a page, on a glass panel, its title a quiet label above what it holds. */
export const Section = ({ title, children }: Readonly<{ title: string; children: ReactNode }>) => (
  <Paper className={classNames(page.section, surfaces.glass)} component="section">
    <Text component="h2" className={page.sectionLabel}>
      {title}
    </Text>
    {children}
  </Paper>
);
