import { SHIFT_SECTIONS } from "@shared/project-tabs";

/** The sections of a shift's page, one shown at a time. */
export const SECTIONS = { items: "items", timeline: "timeline", decisions: "decisions", receipts: "receipts", evidence: "evidence", gates: "gates", changes: "changes", computer: SHIFT_SECTIONS.computer, findings: "findings", log: "log", settings: SHIFT_SECTIONS.settings } as const;

export type ShiftSection = (typeof SECTIONS)[keyof typeof SECTIONS];
