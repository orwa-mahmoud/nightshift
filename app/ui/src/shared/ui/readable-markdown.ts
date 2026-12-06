const HIDDEN_BLOCK = /<!--[\s\S]*?-->/g;
const EXTRA_BLANK_LINES = /\n{3,}/g;

/** A record's Markdown as a person reads it: the comment blocks kept for tools are left out. */
export const readableMarkdown = (markdown: string): string =>
  markdown.replace(HIDDEN_BLOCK, "").replace(EXTRA_BLANK_LINES, "\n\n").trim();
