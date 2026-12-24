export const ITEM_STATES = {
  open: "open",
  ticked: "ticked",
  stopped: "stopped",
} as const;

export type ItemState = (typeof ITEM_STATES)[keyof typeof ITEM_STATES];

/** How an item is closed without being worked: its box stays as it was, and its list says which. */
export const ITEM_CLOSINGS = { alreadyDone: "already-done", notNeeded: "not-needed" } as const;
export type ItemClosing = (typeof ITEM_CLOSINGS)[keyof typeof ITEM_CLOSINGS];
