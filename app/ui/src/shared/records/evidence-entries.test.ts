import { parseBlocks } from "@shared/markdown/parse";
import { describe, expect, it } from "vitest";
import { EVIDENCE_VIEWS, entriesOfBlocks, fileOf, indexOfPath, nameOf, PAIR_SIDES, sideOfPath } from "./evidence-entries";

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

describe("the evidence a viewer steps through", () => {
  it("keeps a before-and-after pair as one step, then the other pictures, then the clips, and leaves other files out", () => {
    const entries = entriesOfBlocks(BLOCKS, PLACE);
    expect(entries.map((entry) => entry.kind)).toEqual([EVIDENCE_VIEWS.pair, EVIDENCE_VIEWS.picture, EVIDENCE_VIEWS.clip]);
    expect(entries.map((entry) => nameOf(entry, "Before", "After"))).toEqual(["Login before · Login after", "The export", "the shift"]);
    expect(entries.every((entry) => entry.item === PLACE.item)).toBe(true);
  });

  it("opens a pair from either of its pictures, on the side that was clicked", () => {
    const entries = entriesOfBlocks(BLOCKS, PLACE);
    expect(indexOfPath(entries, "02-keep/login-after.png")).toBe(0);
    const pair = entries[0];
    if (pair === undefined) throw new Error("the pair is missing");
    expect(sideOfPath(pair, "02-keep/login-after.png")).toBe(PAIR_SIDES.after);
    expect(fileOf(pair, PAIR_SIDES.after).path).toBe("02-keep/login-after.png");
    expect(indexOfPath(entries, "02-keep/export.png")).toBe(1);
    expect(indexOfPath(entries, "02-keep/notes.txt")).toBe(-1);
  });
});
