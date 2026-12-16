/**
 * For a popover that keeps the focus inside while it is open: it is gone at once when it closes. One
 * that fades out still holds the focus, so a click into a field beside it, and what is typed there, is
 * lost.
 */
export const RELEASES_FOCUS = { transitionProps: { duration: 0 } } as const;
