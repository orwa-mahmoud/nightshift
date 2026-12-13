import { readableMarkdown } from "@shared/ui/readable-markdown";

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
  | { readonly kind: "list"; readonly ordered: boolean; readonly items: readonly ListItem[] }
  | { readonly kind: "table"; readonly header: readonly (readonly Inline[])[]; readonly align: readonly CellAlign[]; readonly rows: readonly (readonly (readonly Inline[])[])[] }
  | { readonly kind: "code"; readonly language: string; readonly text: string }
  | { readonly kind: "quote"; readonly blocks: readonly Block[] }
  | { readonly kind: "image"; readonly alt: string; readonly src: string }
  | { readonly kind: "rule" };

const TAB = "    ";
const FENCE = /^\s*(`{3,}|~{3,})\s*([\w+-]*)\s*$/;
const HEADING = /^(#{1,6})\s+(.*?)\s*#*\s*$/;
const RULE = /^\s*(?:-{3,}|\*{3,}|_{3,})\s*$/;
const LIST_ITEM = /^(\s*)(?:([-*+])|(\d+)[.)])\s+(.*)$/;
const CHECKBOX = /^\[([ xX-])\]\s+(.*)$/;
const TABLE_RULE = /^\s*\|?\s*:?-{1,}:?\s*(?:\|\s*:?-{1,}:?\s*)*\|?\s*$/;
const IMAGE_LINE = /^\s*!\[([^\]]*)\]\(([^)\s]+)\)\s*$/;
const QUOTE = /^\s*>\s?(.*)$/;
const INLINE =
  /(`+)(.+?)\1(?!`)|!\[([^\]]*)\]\(([^)\s]+)\)|\[((?:[^\]\\]|\\.)*)\]\(([^)\s]+)(?:\s+"[^"]*")?\)|\*\*(.+?)\*\*|(?<![\w*])\*(?!\s)([^*]+?)(?<!\s)\*(?![\w*])|(?<![\w_])_(?!\s)([^_]+?)(?<!\s)_(?![\w_])|<(https?:\/\/[^>\s]+)>|\bhttps?:\/\/[^\s<>)\]]+[^\s<>)\].,;:!?]/g;
const ESCAPE = /\\([\\`*_{}[\]()#+\-.!|>~])/g;

const text = (value: string): Inline => ({ kind: "text", text: value.replace(ESCAPE, "$1") });

/** The text of a line as its runs: code, bold, emphasis, links and images, the rest as written. */
export const parseInline = (source: string): readonly Inline[] => {
  const out: Inline[] = [];
  let last = 0;
  for (const match of source.matchAll(INLINE)) {
    if (match.index > last) out.push(text(source.slice(last, match.index)));
    last = match.index + match[0].length;
    const [whole, ticks, code, imageAlt, imageSrc, linkText, linkHref, strong, star, underscore, autolink] = match;
    if (ticks !== undefined && code !== undefined) out.push({ kind: "code", text: code.trim() });
    else if (imageSrc !== undefined) out.push({ kind: "image", alt: imageAlt ?? "", src: imageSrc });
    else if (linkHref !== undefined) out.push({ kind: "link", href: linkHref, children: parseInline(linkText ?? "") });
    else if (strong !== undefined) out.push({ kind: "strong", children: parseInline(strong) });
    else if (star !== undefined) out.push({ kind: "emphasis", children: parseInline(star) });
    else if (underscore !== undefined) out.push({ kind: "emphasis", children: parseInline(underscore) });
    else out.push({ kind: "link", href: autolink ?? whole, children: [{ kind: "text", text: autolink ?? whole }] });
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

const indentOf = (line: string): number => (/^\s*/.exec(line.replaceAll("\t", TAB))?.[0] ?? "").length;

const cellsOf = (line: string): string[] => {
  const trimmed = line.trim().replace(/^\|/, "").replace(/\|$/, "");
  return trimmed.split(/(?<!\\)\|/).map((cell) => cell.trim().replaceAll("\\|", "|"));
};

const alignOf = (cell: string): CellAlign => {
  const left = cell.startsWith(":");
  const right = cell.endsWith(":");
  if (left && right) return "center";
  if (right) return "right";
  return left ? "left" : null;
};

const isTableStart = (lines: readonly string[], at: number): boolean =>
  (lines[at] ?? "").includes("|") && TABLE_RULE.test(lines[at + 1] ?? "") && (lines[at + 1] ?? "").includes("-");

const startsBlock = (lines: readonly string[], at: number): boolean => {
  const line = lines[at] ?? "";
  return FENCE.test(line) || HEADING.test(line) || RULE.test(line) || LIST_ITEM.test(line) || QUOTE.test(line) || IMAGE_LINE.test(line) || isTableStart(lines, at);
};

interface Step {
  readonly block: Block;
  readonly next: number;
}

const fenceAt = (lines: readonly string[], at: number): Step | null => {
  const open = FENCE.exec(lines[at] ?? "");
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

const listAt = (lines: readonly string[], at: number): Step | null => {
  const first = LIST_ITEM.exec(lines[at] ?? "");
  if (first === null) return null;
  const indent = indentOf(lines[at] ?? "");
  const ordered = first[3] !== undefined;
  const items: ListItem[] = [];
  let i = at;
  while (i < lines.length) {
    const item = LIST_ITEM.exec(lines[i] ?? "");
    if (item === null || indentOf(lines[i] ?? "") !== indent || (item[3] !== undefined) !== ordered) break;
    const box = CHECKBOX.exec(item[4] ?? "");
    const body: string[] = [];
    i += 1;
    while (i < lines.length) {
      const line = lines[i] ?? "";
      if (line.trim() === "") {
        if (!continuesItem(lines, i + 1, indent)) break;
      } else if (indentOf(line) <= indent) break;
      body.push(line);
      i += 1;
    }
    const inner = body.filter((line) => line.trim() !== "").map(indentOf);
    const cut = inner.length === 0 ? 0 : Math.min(...inner);
    items.push({
      checked: box === null ? null : box[1] !== " ",
      inline: parseInline(box === null ? (item[4] ?? "") : (box[2] ?? "")),
      children: parseLines(body.map((line) => line.replaceAll("\t", TAB).slice(cut))),
    });
    // A blank line between two items of one list does not end it.
    let ahead = i;
    while (ahead < lines.length && (lines[ahead] ?? "").trim() === "") ahead += 1;
    const following = LIST_ITEM.exec(lines[ahead] ?? "");
    if (following !== null && indentOf(lines[ahead] ?? "") === indent && (following[3] !== undefined) === ordered) i = ahead;
  }
  return { block: { kind: "list", ordered, items }, next: i };
};

const paragraphAt = (lines: readonly string[], at: number): Step => {
  const body: string[] = [];
  let i = at;
  while (i < lines.length && (lines[i] ?? "").trim() !== "" && (i === at || !startsBlock(lines, i))) {
    body.push((lines[i] ?? "").trim());
    i += 1;
  }
  return { block: { kind: "paragraph", inline: parseInline(body.join("\n")) }, next: i };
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
    const heading = HEADING.exec(line);
    const image = IMAGE_LINE.exec(line);
    let step: Step | null = fenceAt(lines, i);
    if (step === null && heading !== null) step = { block: { kind: "heading", level: (heading[1] ?? "#").length, inline: parseInline(heading[2] ?? "") }, next: i + 1 };
    if (step === null && RULE.test(line)) step = { block: { kind: "rule" }, next: i + 1 };
    if (step === null && image !== null) step = { block: { kind: "image", alt: image[1] ?? "", src: image[2] ?? "" }, next: i + 1 };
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
