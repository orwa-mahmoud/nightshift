/** The styles of a button that shows its whole title, on as many lines as it takes. */
export const WHOLE_TITLE = {
  root: { height: "auto", minHeight: "var(--button-height)", paddingBlock: 4 },
  label: { whiteSpace: "normal", overflowWrap: "anywhere", textAlign: "start", lineHeight: 1.4 },
} as const;
