import { parseBlocks } from "@shared/markdown/parse";
import { describe, expect, it } from "vitest";
import { EVIDENCE_VIEWS, entriesOfBlocks, filesOf, indexOfPath, nameOf } from "./evidence-entries";

const PLACE = { item: "2. Keep the heading.", receiptId: "02-keep" };

const BLOCKS = parseBlocks(
  [
    "![Login before](./02-keep/login-before.png)",
    "![Login after](./02-keep/login-after.png)",
    "![The export](./02-keep/export.png)",
    "",
    "- The recording: [the shift](./02-keep/run.mp4)",
    "- Notes: [notes.txt](./02-keep/notes.txt)",
  ].join("\n"),
);

const never = (): never => { throw new Error("no evidence was read"); };

describe("the evidence a viewer steps through", () => {
  it("keeps a before-and-after pair as one step, then the other pictures, then the clips, and leaves other files out", () => {
    const entries = entriesOfBlocks(BLOCKS, PLACE);
    expect(entries.map((entry) => entry.kind)).toEqual([EVIDENCE_VIEWS.pair, EVIDENCE_VIEWS.picture, EVIDENCE_VIEWS.clip]);
    expect(entries.map((entry) => nameOf(entry, "Before", "After"))).toEqual(["Login", "The export", "the shift"]);
    expect(entries.every((entry) => entry.item === PLACE.item)).toBe(true);
  });

  it("names a pair by what both pictures show, from its caption or its file name, and by its sides when neither says more", () => {
    const pair = (label: string, path: string) => nameOf(entriesOfBlocks(parseBlocks([`![${label}](./r/${path})`, `![${label.replace("before", "after")}](./r/${path.replace("before", "after")})`].join("\n")), PLACE)[0] ?? never(), "Before", "After");
    expect(pair("19-answer-buttons-before.png", "19-answer-buttons-before.png")).toBe("Answer buttons");
    expect(pair("The page before the fix", "02-page_head-before.png")).toBe("Page head");
    expect(pair("before", "before.png")).toBe("Before · After");
  });

  it("opens a pair from either of its pictures, and shows both, before first", () => {
    const entries = entriesOfBlocks(BLOCKS, PLACE);
    expect(indexOfPath(entries, "02-keep/login-after.png")).toBe(0);
    const pair = entries[0];
    if (pair === undefined) throw new Error("the pair is missing");
    expect(filesOf(pair).map((file) => file.path)).toEqual(["02-keep/login-before.png", "02-keep/login-after.png"]);
    expect(indexOfPath(entries, "02-keep/export.png")).toBe(1);
    expect(indexOfPath(entries, "02-keep/notes.txt")).toBe(-1);
  });
});
