import { describe, expect, it } from "vitest";
import { parseBlocks, plainText, recordParts } from "./parse";

describe("a record's Markdown as blocks", () => {
  it("reads a table as its rows and a nested list as its items, with the tool comments left out", () => {
    const blocks = parseBlocks("Intro line\nsecond line\n\n| Tokens | Amount |\n| --- | ---: |\n| input | 800 |\n| output | 300 |\n\n<!-- tokens 800 0 0 300 0 -->\n- [x] **1. Keep.**\n  - Worker: cursor\n  - Review: none\n- [ ] Two\n\n1. first\n2. second\n");
    expect(blocks.map((block) => block.kind)).toEqual(["paragraph", "table", "list", "list"]);
    const [, table, list, steps] = blocks;
    if (table?.kind !== "table" || list?.kind !== "list" || steps?.kind !== "list") throw new Error("the blocks came out wrong");
    expect(table.header.map(plainText)).toEqual(["Tokens", "Amount"]);
    expect(table.align).toEqual([null, "right"]);
    expect(table.rows.map((row) => row.map(plainText))).toEqual([["input", "800"], ["output", "300"]]);
    expect(list.items.map((item) => [item.checked, plainText(item.inline)])).toEqual([[true, "1. Keep."], [false, "Two"]]);
    const nested = list.items[0]?.children[0];
    expect(nested?.kind === "list" ? nested.items.map((item) => plainText(item.inline)) : null).toEqual(["Worker: cursor", "Review: none"]);
    expect(steps.ordered).toBe(true);
  });

  it("keeps the underscores of a name in any script, and reads those around words as emphasis", () => {
    const inlineOf = (markdown: string) => parseBlocks(markdown).flatMap((block) => (block.kind === "paragraph" ? block.inline : []));
    for (const name of ["night_report_final.md", "отчёт_за_март.md", "تقرير_شهر_مارس.md", "報告_三月_最終.md"]) expect(inlineOf(name)).toEqual([{ kind: "text", text: name }]);
    expect(inlineOf("Это _важно_.")[1]).toEqual({ kind: "emphasis", children: [{ kind: "text", text: "важно" }] });
  });

  it("ends an address at the punctuation of any script, where no space follows it", () => {
    const linksIn = (markdown: string) => parseBlocks(markdown).flatMap((block) => (block.kind === "paragraph" ? block.inline.flatMap((run) => (run.kind === "link" ? [run.href] : [])) : []));
    expect(linksIn("请看 https://example.com/docs。然后运行（https://example.com/a?b=1）、https://example.com/c，完成。")).toEqual(["https://example.com/docs", "https://example.com/a?b=1", "https://example.com/c"]);
    expect(linksIn("انظر https://example.com/docs، ثم \"https://example.com/a\".")).toEqual(["https://example.com/docs", "https://example.com/a"]);
    expect(linksIn("https://ar.wikipedia.org/wiki/مصباح")).toEqual(["https://ar.wikipedia.org/wiki/مصباح"]);
  });

  it("reads a comment quoted as code as the record's own words, and loses none of the lines after it", () => {
    const [quoted, ran, code, last] = parseBlocks("The `<!-- id: a1 -->` mark and `ns plan`. <!-- id: b2 -->\n\n| Command | Said |\n| --- | --- |\n| `grep '<!--' a.md` | <!-- usage |\n| `cargo test` | passed |\n\n```html\n<!-- kept -->\n```\n\nShown <!-- for\ntools --> last.");
    expect(quoted?.kind === "paragraph" ? quoted.inline : null).toEqual([
      { kind: "text", text: "The " },
      { kind: "code", text: "<!-- id: a1 -->" },
      { kind: "text", text: " mark and " },
      { kind: "code", text: "ns plan" },
      { kind: "text", text: "." },
    ]);
    expect(ran?.kind === "table" ? ran.rows.map((row) => row.map(plainText)) : null).toEqual([["grep '<!--' a.md", "<!-- usage"], ["cargo test", "passed"]]);
    expect(code).toEqual({ kind: "code", language: "html", text: "<!-- kept -->" });
    expect(last?.kind === "paragraph" ? plainText(last.inline) : null).toBe("Shown  last.");
  });

  it("keeps code, links and images as what they are, and a fenced block as code", () => {
    const blocks = parseBlocks("Run `npm test` and see [the page](./02-next-b2.md) or https://example.com/a.\n\n![Before](./01-a/before.png)\n\n```text\nline | not a table\n- not a list\n```\n");
    const [paragraph, image, code] = blocks;
    expect(paragraph?.kind === "paragraph" ? paragraph.inline.map((run) => run.kind) : null).toEqual(["text", "code", "text", "link", "text", "link", "text"]);
    expect(image).toEqual({ kind: "image", alt: "Before", src: "./01-a/before.png" });
    expect(code).toEqual({ kind: "code", language: "text", text: "line | not a table\n- not a list" });
  });

  it("reads a link whose words hold brackets, and leaves a bracket before a link as text", () => {
    const link = (text: string) => ({ kind: "link", href: "a.md", children: [{ kind: "text", text }] });
    const inline = (markdown: string) => parseBlocks(markdown).flatMap((block) => (block.kind === "paragraph" ? block.inline : []));
    expect(inline("[[notice] The shift stopped](a.md)")).toEqual([link("[notice] The shift stopped")]);
    expect(inline("[see [the page](a.md)")).toEqual([{ kind: "text", text: "[see " }, link("the page")]);
  });

  it("reads code and bold words that a wrapped line breaks, but none over a blank line", () => {
    const [paragraph, list] = parseBlocks("Run `npm run build --if\n  -present`, then **look at\nthe page**. It ends `here.\n\n- one `long\n  command` and more\n");
    expect(paragraph?.kind === "paragraph" ? paragraph.inline : null).toEqual([
      { kind: "text", text: "Run " },
      { kind: "code", text: "npm run build --if -present" },
      { kind: "text", text: ", then " },
      { kind: "strong", children: [{ kind: "text", text: "look at\nthe page" }] },
      { kind: "text", text: ". It ends `here." },
    ]);
    expect(list?.kind === "list" ? list.items[0]?.inline.map((run) => run.kind) : null).toEqual(["text", "code", "text"]);
  });

  it("reads a target between angle brackets, where it may hold spaces", () => {
    const [paragraph, image] = parseBlocks("See [the page](<./my notes/dusk.md>).\n\n![Before](<./my notes/before.png>)\n");
    expect(paragraph?.kind === "paragraph" ? paragraph.inline[1] : null).toEqual({ kind: "link", href: "./my notes/dusk.md", children: [{ kind: "text", text: "the page" }] });
    expect(image).toEqual({ kind: "image", alt: "Before", src: "./my notes/before.png" });
  });

  it("reads a target whose folder is named in parentheses", () => {
    const [paragraph, image] = parseBlocks("See [the page](app/(auth)/page.tsx), then [the site](https://example.com).\n\n![Before](./(auth)/before.png)\n");
    expect(paragraph?.kind === "paragraph" ? paragraph.inline.flatMap((run) => (run.kind === "link" ? [run.href] : [])) : null).toEqual(["app/(auth)/page.tsx", "https://example.com"]);
    expect(image).toEqual({ kind: "image", alt: "Before", src: "./(auth)/before.png" });
  });

  it("opens a fence whatever its line says of the code, so the text after it stays text", () => {
    const blocks = parseBlocks("```c#\nvar a = 1;\n```\n\nBetween.\n\n```ts title=\"a.ts\"\nconst a = 1;\n```\n\nAfter.\n");
    expect(blocks.map((block) => (block.kind === "code" ? `${block.language}: ${block.text}` : block.kind))).toEqual(["c#: var a = 1;", "paragraph", "ts: const a = 1;", "paragraph"]);
  });

  it("goes on counting where a numbered list goes on after something else", () => {
    const lists = parseBlocks("1. Open it.\n\n```sh\nopen\n```\n\n2. Look.\n3. Close it.\n").flatMap((block) => (block.kind === "list" ? [block.start] : []));
    expect(lists).toEqual([1, 2]);
  });

  it("takes a record apart into its title, its lead and its sections in order", () => {
    const parts = recordParts("# 2. Keep the heading.\n\nThe heading stays.\n\n## Evidence\n\nA file.\n\n### Detail\n\nMore.\n\n## Owner's notes\n\n- one\n");
    expect(parts.title).toBe("2. Keep the heading.");
    expect(parts.lead.map((block) => block.kind)).toEqual(["paragraph"]);
    expect(parts.sections.map((section) => [section.heading, section.blocks.map((block) => block.kind)])).toEqual([
      ["Evidence", ["paragraph", "heading", "paragraph"]],
      ["Owner's notes", ["list"]],
    ]);
  });
});
