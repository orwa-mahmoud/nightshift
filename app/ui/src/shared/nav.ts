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
  readonly icon: Icon;
  /** A key under `nav` in the common word file. */
  readonly labelKey: NavLabelKey;
  /** Live state the entry shows; a hook, so it can read the feature's own data. */
  readonly useIndicator?: () => NavIndicator;
}
