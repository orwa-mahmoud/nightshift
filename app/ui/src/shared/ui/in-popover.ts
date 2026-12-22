/**
 * For a list whose field sits in a popover that a press outside closes: it opens inside the popover, so
 * choosing in it is not a press outside. Everywhere else a list opens over the window or the card it is in.
 */
export const IN_POPOVER = { withinPortal: false } as const;
