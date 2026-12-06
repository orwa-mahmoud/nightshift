import { describe, expect, it } from "vitest";
import { parseHistoryIndex } from "./history-index.js";

describe("history index", () => {
  it("reads a filed shift and leaves the condensed section out of the list", () => {
    const parsed = parseHistoryIndex(`# Archived shifts

<!-- nightshift:history -->
| Date | Shift |
| --- | --- |
<!-- /nightshift:history -->

## 2026-10-02 — Count the lines (0.53.0)

\`\`\`text
# history-context / preset
objective: Count the lines in each note
contracts: c0un
\`\`\`
host: claude · shift c33df003e9703303 · work target: keel, repository · branch shift/count-lines from abc
outcome: 1/1 ticked
usage: 15m working, input 100, output 40
ending: done
open items: none

## Condensed history

Kept the line counts.
`);
    expect(parsed.condensed).toBe("Kept the line counts.");
    expect(parsed.entries).toHaveLength(1);
    expect(parsed.entries[0]).toMatchObject({
      folder: "2026-10-02",
      title: "Count the lines",
      version: "0.53.0",
      objective: "Count the lines in each note",
      contracts: "c0un",
      host: "claude",
      shiftId: "c33df003e9703303",
      workTarget: "keel, repository",
      branch: "shift/count-lines",
      base: "abc",
      usage: "15m working, input 100, output 40",
      ending: "done",
      openItems: "none",
      verification: null,
    });
  });
});
