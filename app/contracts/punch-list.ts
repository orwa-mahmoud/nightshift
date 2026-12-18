export const ITEM_STATES = {
  open: "open",
  ticked: "ticked",
  stopped: "stopped",
} as const;

export type ItemState = (typeof ITEM_STATES)[keyof typeof ITEM_STATES];
