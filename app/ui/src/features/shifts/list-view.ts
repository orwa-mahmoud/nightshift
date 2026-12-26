/** How a shift's lists are drawn. Cards first, so that is the default. */
export const LIST_VIEWS = ["cards", "table"] as const;
export type ListView = (typeof LIST_VIEWS)[number];

/** The address keeps the cards and table choice, so a reload opens the same one. */
export const LIST_VIEW_PARAM = "view";
