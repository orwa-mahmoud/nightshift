/** The two skills that look after a project's filed history: one summarizes it and keeps every original, the other then deletes the originals the person says yes to. */
export const HISTORY_SKILLS = { organize: "organize-history", cleanup: "history-cleanup" } as const;
export type HistorySkill = (typeof HISTORY_SKILLS)[keyof typeof HISTORY_SKILLS];
