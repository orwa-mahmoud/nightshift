import { matchPath } from "react-router";
import type { Icon } from "@tabler/icons-react";
import type common from "../locales/en/common.json";

export type NavLabelKey = keyof (typeof common)["nav"];

export interface NavIndicator {
  /** A number shown on the entry, such as decisions waiting. */
  readonly count?: number;
  /** A dot for something running, such as a shift. */
  readonly running?: boolean;
}

export interface NavEntry {
  readonly id: string;
  readonly path: string;
  /** A route whose children belong to this navigation section. */
  readonly sectionPath?: string;
  /** Pages of their own that are reached from this entry's page, not from the dock. */
  readonly leadsTo?: readonly string[];
  readonly icon: Icon;
  /** A key under `nav` in the common word file. */
  readonly labelKey: NavLabelKey;
  /** Live state the entry shows; a hook, so it can read the feature's own data. */
  readonly useIndicator?: () => NavIndicator;
}

/** Where a path stands for an entry: on its own page, inside its section, or elsewhere. */
export const placeOf = (entry: NavEntry, pathname: string): "page" | "section" | null => {
  if (matchPath(entry.path, pathname) !== null) return "page";
  const sectionPath = entry.sectionPath ?? (entry.path === "/" ? undefined : entry.path);
  const held = [...(sectionPath === undefined ? [] : [sectionPath]), ...(entry.leadsTo ?? [])];
  return held.some((path) => matchPath({ path, end: false }, pathname) !== null) ? "section" : null;
};

/** The entry whose page or section a path is in, if any. */
export const entryOf = (entries: readonly NavEntry[], pathname: string): NavEntry | undefined =>
  entries.find((entry) => placeOf(entry, pathname) === "page") ?? entries.find((entry) => placeOf(entry, pathname) === "section");
