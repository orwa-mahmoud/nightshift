import { FENCE, readableMarkdown } from "@shared/ui/readable-markdown";

/** A run of text inside a block. */
export type Inline =
  | { readonly kind: "text"; readonly text: string }
  | { readonly kind: "strong"; readonly children: readonly Inline[] }
  | { readonly kind: "emphasis"; readonly children: readonly Inline[] }
  | { readonly kind: "code"; readonly text: string }
  | { readonly kind: "link"; readonly href: string; readonly children: readonly Inline[] }
  | { readonly kind: "image"; readonly alt: string; readonly src: string };

export interface ListItem {
  /** Null for an item without a checkbox. */
  readonly checked: boolean | null;
  readonly inline: readonly Inline[];
  readonly children: readonly Block[];
}

export type CellAlign = "left" | "right" | "center" | null;

/** One part of a record as a person reads it. */
export type Block =
  | { readonly kind: "heading"; readonly level: number; readonly inline: readonly Inline[] }
  | { readonly kind: "paragraph"; readonly inline: readonly Inline[] }
  | { readonly kind: "list"; readonly ordered: boolean; /** The number a numbered list opens with. */ readonly start: number; readonly items: readonly ListItem[] }
  | { readonly kind: "table"; readonly header: readonly (readonly Inline[])[]; readonly align: readonly CellAlign[]; readonly rows: readonly (readonly (readonly Inline[])[])[] }
  | { readonly kind: "code"; readonly language: string; readonly text: string }
  | { readonly kind: "quote"; readonly blocks: readonly Block[] }
  | { readonly kind: "image"; readonly alt: string; readonly src: string }
  | { readonly kind: "rule" };

const TAB = "    ";
/** The opening of a heading: one to six hashes and a space. */
const HEADING_MARK = /^(#{1,6})\s/;
const RULE = /^\s*(?:-{3,}|\*{3,}|_{3,})\s*$/;
/** The opening of a list item: its indent, a bullet or a number, and a space. */
const LIST_MARK = /^\s*(?:[-*+]|(\d+)[.)])\s/;
const CHECKBOX = /^\[([ xX-])\]\s(.*)$/;
/** One cell of a table's rule line: dashes, with a colon at either end for its alignment. */
const TABLE_RULE_CELL = /^:?-+:?$/;
/** Where a link or an image leads, as it is written: between angle brackets, or without a space, where a folder's name may hold parentheses. */
const TARGET = String.raw`(<[^<>\n]+>|(?:[^()\s]|\([^()\s]*\))+)`;
const IMAGE = String.raw`!\[([^\]]*)\]\(${TARGET}\)`;
const IMAGE_LINE = new RegExp(String.raw`^\s*${IMAGE}\s*$`);
const QUOTE = /^\s*>\s?(.*)$/;
/** A character that ends a line, as a pattern's `.`, `^` and `$` read it. */
export const LINE_BREAK = /[\n\r\u2028\u2029]/;
const BLANK_LINE = /\n[ \t]*\n/;
const ESCAPE = /\\([\\`*_{}[\]()#+\-.!|>~])/g;

/** Where a link or an image leads: as written, or what stands between the angle brackets a target with spaces is written in. */
const targetOf = (written = ""): string => (written.startsWith("<") && written.endsWith(">") ? written.slice(1, -1) : written);

/** Words a paragraph wrapped, on one line. */
const unwrapped = (value: string): string =>
  value
    .split("\n")
    .map((line) => line.trim())
    .join(" ")
    .trim();

const text = (value: string): Inline => ({ kind: "text", text: value.replace(ESCAPE, "$1") });

/** What a line says after its mark and the spaces that follow it; null when it breaks inside. */
export const lineRest = (rest: string): string | null => {
  const words = rest.trimStart();
  return LINE_BREAK.test(words) ? null : words;
};

/** `value` without the hashes it ends with. */
const withoutClosingHashes = (value: string): string => {
  let end = value.length;
  while (end > 0 && value[end - 1] === "#") end -= 1;
  return value.slice(0, end);
};

/** A heading line's level and words, without the hashes that may close it; null for any other line. */
const headingOf = (line: string): { readonly level: number; readonly text: string } | null => {
  const open = HEADING_MARK.exec(line);
  if (open?.[1] === undefined) return null;
  const words = lineRest(withoutClosingHashes(line.slice(open[0].length).trimEnd()).trimEnd());
  return words === null ? null : { level: open[1].length, text: words };
};

/** A list item line: whether its list is numbered, its number, and its words; null for any other line. */
const listItemOf = (line: string): { readonly ordered: boolean; readonly number: number; readonly text: string } | null => {
  const open = LIST_MARK.exec(line);
  if (open === null) return null;
  const words = lineRest(line.slice(open[0].length));
  return words === null ? null : { ordered: open[1] !== undefined, number: Number(open[1] ?? 1), text: words };
};

/** Where a run that starts at `at` ends, with the run it is; null when none starts there. */
interface InlineMatch {
  readonly end: number;
  readonly run: Inline;
}

/** One kind of run: the pattern that finds it where it starts, and the run a match is. */
interface InlineRule {
  readonly pattern: RegExp;
  readonly run: (match: RegExpExecArray) => Inline;
}

/**
 * A code span at `at`: a run of backticks, at least one character of the same paragraph, and as many
 * backticks again that no other backtick follows. A shorter opening run is tried when the whole one
 * finds no close. A line break inside it is a space: the paragraph was only wrapped there.
 */
const codeAt = (source: string, at: number): InlineMatch | null => {
  let longest = 0;
  while (source[at + longest] === "`") longest += 1;
  const paragraphEnd = source.slice(at).search(BLANK_LINE);
  const limit = paragraphEnd === -1 ? source.length : at + paragraphEnd;
  for (let ticks = longest; ticks > 0; ticks -= 1) {
    const mark = "`".repeat(ticks);
    for (let close = source.indexOf(mark, at + ticks + 1); close !== -1 && close <= limit; close = source.indexOf(mark, close + 1)) {
      if (source[close + ticks] !== "`") return { end: close + ticks, run: { kind: "code", text: unwrapped(source.slice(at + ticks, close)) } };
    }
  }
  return null;
};

/** The punctuation of Arabic, Chinese and Japanese, which ends an address: no space need follow it, and no address holds it unescaped. */
const WIDE_MARKS = "،؛؟、。，；：！？（）「」『』【】《》“”";

/** The runs other than code, in the order they are tried where a run could start. */
const INLINE_RULES: readonly InlineRule[] = [
  { pattern: new RegExp(IMAGE, "y"), run: (match) => ({ kind: "image", alt: match[1] ?? "", src: targetOf(match[2]) }) },
  { pattern: new RegExp(String.raw`\[((?:[^[\]\\]|\\.|\[[^[\]]*\])*)\]\(${TARGET}(?:\s+"[^"]*")?\)`, "y"), run: (match) => ({ kind: "link", href: targetOf(match[2]), children: parseInline(match[1] ?? "") }) },
  { pattern: /\*\*(?!\s)((?:(?!\n[ \t]*\n)[^])+?)(?<!\s)\*\*/y, run: (match) => ({ kind: "strong", children: parseInline(match[1] ?? "") }) },
  { pattern: /(?<![\w*])\*(?!\s)([^*]+?)(?<!\s)\*(?![\w*])/y, run: (match) => ({ kind: "emphasis", children: parseInline(match[1] ?? "") }) },
  { pattern: /(?<![\p{L}\p{M}\p{N}_])_(?!\s)([^_]+?)(?<!\s)_(?![\p{L}\p{M}\p{N}_])/uy, run: (match) => ({ kind: "emphasis", children: parseInline(match[1] ?? "") }) },
  { pattern: /<(https?:\/\/[^>\s]+)>/y, run: (match) => ({ kind: "link", href: match[1] ?? "", children: [{ kind: "text", text: match[1] ?? "" }] }) },
  { pattern: new RegExp(String.raw`\bhttps?://[^\s<>)\]"${WIDE_MARKS}]+[^\s<>)\]"${WIDE_MARKS}.,;:!?]`, "y"), run: (match) => ({ kind: "link", href: match[0], children: [{ kind: "text", text: match[0] }] }) },
];

/** The characters a run can start with: a code span's backtick, then each rule's first character. */
const RUN_STARTS = new Set(["`", "!", "[", "*", "_", "<", "h"]);

/** The run that starts at `at`, trying code first and then each rule in order; null when none does. */
const runAt = (source: string, at: number): InlineMatch | null => {
  if (!RUN_STARTS.has(source[at] ?? "")) return null;
  if (source[at] === "`") return codeAt(source, at);
  for (const rule of INLINE_RULES) {
    rule.pattern.lastIndex = at;
    const match = rule.pattern.exec(source);
    if (match !== null) return { end: at + match[0].length, run: rule.run(match) };
  }
  return null;
};

/** The text of a line as its runs: code, bold, emphasis, links and images, the rest as written. */
export const parseInline = (source: string): readonly Inline[] => {
  const out: Inline[] = [];
  let last = 0;
  let at = 0;
  while (at < source.length) {
    const found = runAt(source, at);
    if (found === null) {
      at += 1;
      continue;
    }
    if (at > last) out.push(text(source.slice(last, at)));
    out.push(found.run);
    last = found.end;
    at = found.end;
  }
  if (last < source.length) out.push(text(source.slice(last)));
  return out;
};

/** The words of some runs, without their marks. */
export const plainText = (inline: readonly Inline[]): string =>
  inline
    .map((run) => {
      if (run.kind === "text" || run.kind === "code") return run.text;
      if (run.kind === "image") return run.alt;
      return plainText(run.children);
    })
    .join("");

/** One line of Markdown as its words, without their marks, for where only plain text can stand, such as a name for a screen reader. */
export const plainWords = (source: string): string => plainText(parseInline(source));

const indentOf = (line: string): number => (/^\s*/.exec(line.replaceAll("\t", TAB))?.[0] ?? "").length;

const cellsOf = (line: string): string[] => {
  const trimmed = line.trim().replace(/^\|/, "").replace(/\|$/, "");
  return trimmed.split(/(?<!\\)\|/).map((cell) => cell.trim().replaceAll(String.raw`\|`, "|"));
};

const alignOf = (cell: string): CellAlign => {
  const left = cell.startsWith(":");
  const right = cell.endsWith(":");
  if (left && right) return "center";
  if (right) return "right";
  return left ? "left" : null;
};

/** A table's rule line: cells of dashes between pipes, the outer pipes optional. */
const isTableRule = (line: string): boolean => cellsOf(line).every((cell) => TABLE_RULE_CELL.test(cell));

const isTableStart = (lines: readonly string[], at: number): boolean =>
  (lines[at] ?? "").includes("|") && isTableRule(lines[at + 1] ?? "") && (lines[at + 1] ?? "").includes("-");

const startsBlock = (lines: readonly string[], at: number): boolean => {
  const line = lines[at] ?? "";
  return FENCE.test(line.trim()) || headingOf(line) !== null || RULE.test(line) || listItemOf(line) !== null || QUOTE.test(line) || IMAGE_LINE.test(line) || isTableStart(lines, at);
};

interface Step {
  readonly block: Block;
  readonly next: number;
}

const fenceAt = (lines: readonly string[], at: number): Step | null => {
  const open = FENCE.exec((lines[at] ?? "").trim());
  if (open?.[1] === undefined) return null;
  const mark = open[1];
  const body: string[] = [];
  let i = at + 1;
  while (i < lines.length && !(lines[i] ?? "").trim().startsWith(mark)) {
    body.push(lines[i] ?? "");
    i += 1;
  }
  return { block: { kind: "code", language: open[2] ?? "", text: body.join("\n") }, next: i + 1 };
};

const tableAt = (lines: readonly string[], at: number): Step | null => {
  if (!isTableStart(lines, at)) return null;
  const header = cellsOf(lines[at] ?? "").map(parseInline);
  const align = cellsOf(lines[at + 1] ?? "").map(alignOf);
  const rows: (readonly Inline[])[][] = [];
  let i = at + 2;
  while (i < lines.length && (lines[i] ?? "").includes("|") && (lines[i] ?? "").trim() !== "") {
    rows.push(cellsOf(lines[i] ?? "").map(parseInline));
    i += 1;
  }
  return { block: { kind: "table", header, align, rows }, next: i };
};

const quoteAt = (lines: readonly string[], at: number): Step | null => {
  if (!QUOTE.test(lines[at] ?? "")) return null;
  const body: string[] = [];
  let i = at;
  for (let quoted = QUOTE.exec(lines[i] ?? ""); quoted !== null; quoted = QUOTE.exec(lines[i] ?? "")) {
    body.push(quoted[1] ?? "");
    i += 1;
  }
  return { block: { kind: "quote", blocks: parseLines(body) }, next: i };
};

/** Whether the lines after a blank one still belong to the list item indented at `indent`. */
const continuesItem = (lines: readonly string[], from: number, indent: number): boolean => {
  const next = lines.slice(from).find((line) => line.trim() !== "");
  return next !== undefined && indentOf(next) > indent;
};

/** Where the body of a list item indented at `indent` ends, from the line after the item's own. */
const itemEnd = (lines: readonly string[], from: number, indent: number): number => {
  let i = from;
  while (i < lines.length) {
    const line = lines[i] ?? "";
    const ends = line.trim() === "" ? !continuesItem(lines, i + 1, indent) : indentOf(line) <= indent;
    if (ends) break;
    i += 1;
  }
  return i;
};

/** How many lines from `at` on go on with the paragraph the line before them is in. */
const wrappedLines = (lines: readonly string[], at: number): number => {
  let i = at;
  while (i < lines.length && (lines[i] ?? "").trim() !== "" && !startsBlock(lines, i)) i += 1;
  return i - at;
};

/** A list item from its words and the lines below them: those that wrap its words, then its nested blocks. */
const listItem = (words: string, below: readonly string[]): ListItem => {
  const wrapped = wrappedLines(below, 0);
  const body = below.slice(wrapped);
  const box = CHECKBOX.exec(words);
  const said = [box === null ? words : (box[2] ?? "").trimStart(), ...below.slice(0, wrapped).map((line) => line.trim())];
  const inner = body.filter((line) => line.trim() !== "").map(indentOf);
  const cut = inner.length === 0 ? 0 : Math.min(...inner);
  return {
    checked: box === null ? null : box[1] !== " ",
    inline: parseInline(said.join("\n").trimStart()),
    children: parseLines(body.map((line) => line.replaceAll("\t", TAB).slice(cut))),
  };
};

interface ItemAt {
  readonly at: number;
  readonly words: string;
}

/** The next item of the same list after `from`; a blank line between two items of one list does not end it. */
const followingItem = (lines: readonly string[], from: number, indent: number, ordered: boolean): ItemAt | null => {
  let ahead = from;
  while (ahead < lines.length && (lines[ahead] ?? "").trim() === "") ahead += 1;
  const line = lines[ahead] ?? "";
  const item = listItemOf(line);
  return item !== null && indentOf(line) === indent && item.ordered === ordered ? { at: ahead, words: item.text } : null;
};

const listAt = (lines: readonly string[], at: number): Step | null => {
  const first = listItemOf(lines[at] ?? "");
  if (first === null) return null;
  const indent = indentOf(lines[at] ?? "");
  const items: ListItem[] = [];
  let next = at;
  for (let item: ItemAt | null = { at, words: first.text }; item !== null; item = followingItem(lines, next, indent, first.ordered)) {
    next = itemEnd(lines, item.at + 1, indent);
    items.push(listItem(item.words, lines.slice(item.at + 1, next)));
  }
  return { block: { kind: "list", ordered: first.ordered, start: first.number, items }, next };
};

const paragraphAt = (lines: readonly string[], at: number): Step => {
  const next = at + 1 + wrappedLines(lines, at + 1);
  const said = lines.slice(at, next).map((line) => line.trim());
  return { block: { kind: "paragraph", inline: parseInline(said.join("\n")) }, next };
};

const parseLines = (lines: readonly string[]): readonly Block[] => {
  const blocks: Block[] = [];
  let i = 0;
  while (i < lines.length) {
    const line = lines[i] ?? "";
    if (line.trim() === "") {
      i += 1;
      continue;
    }
    const heading = headingOf(line);
    const image = IMAGE_LINE.exec(line);
    let step: Step | null = fenceAt(lines, i);
    if (step === null && heading !== null) step = { block: { kind: "heading", level: heading.level, inline: parseInline(heading.text) }, next: i + 1 };
    if (step === null && RULE.test(line)) step = { block: { kind: "rule" }, next: i + 1 };
    if (step === null && image !== null) step = { block: { kind: "image", alt: image[1] ?? "", src: targetOf(image[2]) }, next: i + 1 };
    step ??= tableAt(lines, i) ?? listAt(lines, i) ?? quoteAt(lines, i) ?? paragraphAt(lines, i);
    blocks.push(step.block);
    i = step.next;
  }
  return blocks;
};

/** A record's Markdown as the blocks a person reads; the comment blocks kept for tools are left out. */
export const parseBlocks = (markdown: string): readonly Block[] => parseLines(readableMarkdown(markdown).replaceAll("\r\n", "\n").split("\n"));

/** One titled part of a record: a `##` heading and what is under it. */
export interface RecordSection {
  readonly heading: string;
  readonly blocks: readonly Block[];
}

/** A record taken apart: its title, what it says before its first section, and its sections in order. */
export interface RecordParts {
  readonly title: string | null;
  readonly lead: readonly Block[];
  readonly sections: readonly RecordSection[];
}

const SECTION_LEVEL = 2;

/** A record's title, lead and `##` sections. A record without sections is all lead. */
export const recordParts = (markdown: string): RecordParts => {
  const blocks = parseBlocks(markdown);
  const first = blocks[0];
  const titled = first?.kind === "heading" && first.level === 1;
  const lead: Block[] = [];
  const sections: { heading: string; blocks: Block[] }[] = [];
  for (const block of titled ? blocks.slice(1) : blocks) {
    if (block.kind === "heading" && block.level === SECTION_LEVEL) sections.push({ heading: plainText(block.inline).trim(), blocks: [] });
    else (sections.at(-1)?.blocks ?? lead).push(block);
  }
  return { title: titled ? plainText(first.inline).trim() : null, lead, sections };
};

/** A heading as the key the app knows a section by: its words in lower case. */
export const sectionKey = (heading: string): string => heading.toLowerCase().replace(/[^a-z0-9]+/g, " ").trim();
