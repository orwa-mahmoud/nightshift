import { IconCamera, IconChecklist, IconFiles, IconGitCommit, IconGauge, IconReceipt2, type Icon } from "@tabler/icons-react";
import type { SidePart } from "./draft";

/** The icon of each part of an item. */
export const PART_ICONS: Readonly<Record<SidePart, Icon>> = {
  verify: IconChecklist,
  evidence: IconCamera,
  touches: IconFiles,
  budget: IconGauge,
  receipt: IconReceipt2,
  commit: IconGitCommit,
};
