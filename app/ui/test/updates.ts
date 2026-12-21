import type { UpdatesReport } from "@contracts/updates";

/** Nothing newer than what is there. */
export const UP_TO_DATE: UpdatesReport = { checkedAt: 1, failed: false, core: "0.1.0", screens: { version: "1.0.0", ready: null }, plugin: { newest: "0.57.0", old: [] } };
