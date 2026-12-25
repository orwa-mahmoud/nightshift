const OPENS = "<!--";
const CLOSES = "-->";
const EXTRA_BLANK_LINES = /\n{3,}/g;
/** The line that opens a fence, read trimmed: three or more backticks or tildes, the code's language, and whatever else is said of it. */
export const FENCE = /^(`{3,}(?!`)|~{3,}(?!~))(?!.*`)\s*(\S*)/;
/** Code inside a line. */
const CODE = /(?<!`)(`+)(?!`).+?(?<!`)\1(?!`)/g;
/** Code inside a line, or a comment that opens and closes in it. */
const CODE_OR_COMMENT = new RegExp(`${CODE.source}|${OPENS}.*?${CLOSES}`, "g");

/** Where a comment that goes on below `line` opens in it; -1 when none does. A row of a table ends every comment it holds. */
const openAt = (line: string): number =>
  line.includes(OPENS) && !line.trimStart().startsWith("|") ? line.replace(CODE, (code) => " ".repeat(code.length)).indexOf(OPENS) : -1;

/**
 * A record's Markdown as a person reads it: the comments kept for tools are left out. One that is
 * quoted as code is what the record says, so it stays, and takes nothing after it along.
 */
export const readableMarkdown = (markdown: string): string => {
  if (!markdown.includes(OPENS)) return markdown.replace(EXTRA_BLANK_LINES, "\n\n").trim();
  const lines = markdown.split("\n");
  const lastClose = lines.findLastIndex((line) => line.includes(CLOSES));
  const kept: string[] = [];
  let fence: string | null = null;
  /** What stands before a comment that is not closed yet. */
  let before: string | null = null;
  lines.forEach((written, at) => {
    let line = written;
    if (before !== null) {
      const end = line.indexOf(CLOSES);
      if (end === -1) return;
      line = before + line.slice(end + CLOSES.length);
      before = null;
    }
    const opened: string | null = fence ?? FENCE.exec(line.trim())?.[1] ?? null;
    if (opened !== null) {
      fence = fence !== null && line.trim().startsWith(fence) ? null : opened;
      kept.push(line);
      return;
    }
    if (line.includes(OPENS)) line = line.replace(CODE_OR_COMMENT, (part) => (part.startsWith(OPENS) ? "" : part));
    const open = at < lastClose ? openAt(line) : -1;
    if (open === -1) kept.push(line);
    else before = line.slice(0, open);
  });
  return kept.join("\n").replace(EXTRA_BLANK_LINES, "\n\n").trim();
};
