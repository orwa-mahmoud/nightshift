import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";
import { EVIDENCE_KINDS, ITEM_STATES, MESSAGE_SENDERS, RUN_PLACES, RUN_ROLES, RUN_STATES } from "../../contracts/runs.js";
import type { RunDetail } from "../../contracts/runs.js";
import { fileSystemRunReader } from "./run-store.js";

const harbor = fileURLToPath(new URL("../../fixtures/harbor", import.meta.url));
const keel = fileURLToPath(new URL("../../fixtures/keel", import.meta.url));

const byId = (runs: readonly RunDetail[], id: string): RunDetail => {
  const run = runs.find((candidate) => candidate.id === id);
  if (run === undefined) throw new Error(`missing run ${id}`);
  return run;
};

describe("fixture runs", () => {
  it("reads harbor's live shift, its filed shift and that shift's helper", async () => {
    const runs = await fileSystemRunReader.readAll(harbor);
    expect(runs.map((run) => run.id)).toEqual([
      "2026-11-18~export-notes",
      "2026-11-18~export-notes-helper-n2co",
      "tidy-logs",
    ]);

    const tidy = byId(runs, "tidy-logs");
    expect(tidy.place).toBe(RUN_PLACES.live);
    expect(tidy.state).toBe(RUN_STATES.armed);
    expect(tidy.title).toBe("Tidy the logs");
    expect(tidy.open).toBe(1);
    expect(tidy.ticked).toBe(1);
    expect(tidy.openItemId).toBe("r0un");
    expect(tidy.tokens).toEqual({ input: 500, cacheWrite: 50, cacheRead: 1000, output: 200, reasoning: 20 });
    expect(tidy.models).toEqual([{ host: "claude", model: "claude-haiku" }]);
    expect(tidy.time).toEqual({ workingSeconds: 1800, pausedSeconds: 0 });
    expect(tidy.items).toEqual([
      { number: 1, id: "t1dy", title: "Drop empty log lines.", state: ITEM_STATES.ticked, receiptId: "01-drop-empty-log-lines-t1dy" },
      { number: 2, id: "r0un", title: "Leave the running shift a note.", state: ITEM_STATES.open, receiptId: null },
    ]);
    expect(tidy.shiftLog?.lines).toEqual([
      "- 2026-12-01 22:00 (UTC+04:00) · shift started · run tidy-logs · 2 items · coordinator claude",
      "2026-12-01 22:00 (UTC+04:00) · watchman armed · every 10m",
      "2026-12-01 22:30 (UTC+04:00) · item 1 ticked · Drop empty log lines",
      "2026-12-01 22:31 (UTC+04:00) · item 2 started · Leave the running shift a note",
    ]);
    expect(tidy.snags?.entries).toEqual([
      { text: "A blank log line was counted as an entry · a two-line sample · fixed in the tidy pass · 2026-12-01" },
    ]);
    expect(tidy.messages?.path).toBe(".nightshift/runs/tidy-logs/inbox/messages.md");
    expect(tidy.messages?.messages).toEqual([
      { from: MESSAGE_SENDERS.owner, time: "2026-12-01 22:10:00 (UTC+04:00)", text: "Leave the blank lines out of the tidy pass." },
      { from: MESSAGE_SENDERS.worker, time: "2026-12-01 22:12:00 (UTC+04:00)", text: "The tidy pass drops them. The decision is answered, and the next item is still open." },
    ]);
    expect(tidy.evidence).toEqual([]);

    const filed = byId(runs, "2026-11-18~export-notes");
    expect(filed.place).toBe(RUN_PLACES.filed);
    expect(filed.filedOn).toBe("2026-11-18");
    expect(filed.state).toBe(RUN_STATES.ended);
    expect(filed.title).toBe("Export notes to a folder");
    expect(filed.tokens).toEqual({ input: 1800, cacheWrite: 300, cacheRead: 5000, output: 700, reasoning: 90 });
    expect(filed.models).toEqual([
      { host: "claude", model: "claude-sonnet" },
      { host: "cursor", model: "composer-2.5" },
    ]);
    expect(filed.time).toEqual({ workingSeconds: 6300, pausedSeconds: 1200 });
    expect(filed.items.map((item) => [item.id, item.state, item.receiptId])).toEqual([
      ["w1ex", ITEM_STATES.ticked, "01-write-the-folder-export-w1ex"],
      ["n2co", ITEM_STATES.ticked, "02-keep-the-column-heading-n2co"],
    ]);
    expect(filed.receipts.map((receipt) => receipt.id)).toEqual([
      "01-write-the-folder-export-w1ex",
      "02-keep-the-column-heading-n2co",
      "architecture",
      "morning-2026-11-18-a11ce001e9701101",
      "previous-report",
      "shift-map",
    ]);
    expect(filed.evidence.map((item) => [item.id, item.kind])).toEqual([
      ["b-notes", EVIDENCE_KINDS.finding],
      ["c-export", EVIDENCE_KINDS.finding],
      ["receipts~02-keep-the-column-heading-n2co~architecture.md", EVIDENCE_KINDS.file],
      ["receipts~02-keep-the-column-heading-n2co~sample-columns.txt", EVIDENCE_KINDS.file],
    ]);
    expect(filed.snags?.entries[0]?.text).toBe(
      "The column count was off by one · a sample file of three columns · fixed in the export · 2026-11-18",
    );
    expect(filed.snags?.filed).toEqual({ label: "open snags", path: "../../../../inbox/snag-log.md" });
    expect(filed.helpers.map((helper) => helper.id)).toEqual(["2026-11-18~export-notes-helper-n2co"]);

    const helper = byId(runs, "2026-11-18~export-notes-helper-n2co");
    expect(helper.role).toBe(RUN_ROLES.helper);
    expect(helper.parentId).toBe(filed.id);
    expect(helper.itemId).toBe("n2co");
    expect(helper.title).toBe("Keep the column heading.");
    expect(helper.state).toBe(RUN_STATES.ended);
    expect(helper.models).toEqual([{ host: "cursor", model: "composer-2.5" }]);
    expect(helper.time).toEqual({ workingSeconds: 2700, pausedSeconds: 1200 });
    expect(helper.tokens).toEqual({ input: 0, cacheWrite: 0, cacheRead: 0, output: 0, reasoning: 0 });
  });

  it("reads keel's live shift and its filed shift", async () => {
    const runs = await fileSystemRunReader.readAll(keel);
    expect(runs.map((run) => run.id)).toEqual(["2026-10-02~count-lines", "sort-index"]);

    const live = byId(runs, "sort-index");
    expect(live.state).toBe(RUN_STATES.armed);
    expect(live.title).toBe("Sort the index");
    expect(live.tokens).toEqual({ input: 120, cacheWrite: 10, cacheRead: 240, output: 60, reasoning: 8 });
    expect(live.models).toEqual([{ host: "claude", model: "claude-haiku" }]);
    expect(live.time).toEqual({ workingSeconds: 900, pausedSeconds: 0 });
    expect(live.items.map((item) => [item.id, item.state])).toEqual([
      ["s0rt", ITEM_STATES.ticked],
      ["o1pn", ITEM_STATES.open],
    ]);
    expect(live.snags?.entries[0]?.text).toBe(
      "The index sorted titles with the case folded · a title pair that differed only by case · fixed in the sort · 2026-12-02",
    );

    const filed = byId(runs, "2026-10-02~count-lines");
    expect(filed.state).toBe(RUN_STATES.ended);
    expect(filed.title).toBe("Count the lines");
    expect(filed.tokens).toEqual({ input: 100, cacheWrite: 10, cacheRead: 200, output: 40, reasoning: 5 });
    expect(filed.models).toEqual([{ host: "claude", model: "claude-sonnet" }]);
    expect(filed.time).toEqual({ workingSeconds: 900, pausedSeconds: 0 });
    expect(filed.items.map((item) => [item.id, item.state, item.receiptId])).toEqual([
      ["c0un", ITEM_STATES.ticked, "01-count-the-lines-in-each-note-c0un"],
    ]);
    expect(filed.snags?.entries[0]?.text).toBe(
      "A note with no trailing newline was counted short · a one-line sample · fixed in the count · 2026-10-02",
    );
  });
});
