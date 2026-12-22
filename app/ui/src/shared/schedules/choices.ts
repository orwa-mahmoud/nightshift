/** What a run does while the one before it is still going; the first is what stands until the person says otherwise. */
export const OVERLAPS = ["skip", "queue"] as const;
/** What a cleanup schedule does each time: preview records what Cleaner finds, apply removes it. */
export const CLEAN_MODES = ["preview", "apply"] as const;
/** What becomes of a time that passed while the app was closed; the first is what stands until the person says otherwise. */
export const MISSED = ["run", "skip"] as const;
