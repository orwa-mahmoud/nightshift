import { classNames } from "@core/class-names";
import { Paper, Text } from "@mantine/core";
import type { ReactNode } from "react";
import page from "./page.module.css";
import surfaces from "./surfaces.module.css";

/** The quiet label that names a part of a page. */
export const SectionLabel = ({ children }: Readonly<{ children: ReactNode }>) => (
  <Text component="h2" className={page.sectionLabel}>
    {children}
  </Text>
);

/** A part of a page, on a glass panel, its title a quiet label above what it holds; without one when the heading above already names it. */
export const Section = ({ title, children }: Readonly<{ title?: string; children: ReactNode }>) => (
  <Paper className={classNames(page.section, surfaces.glass)} component="section" data-panel>
    {title !== undefined && <SectionLabel>{title}</SectionLabel>}
    {children}
  </Paper>
);
