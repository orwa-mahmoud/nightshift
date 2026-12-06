import { describe, expect, it } from "vitest";
import { ITEM_STATES, MESSAGE_SENDERS } from "../../../contracts/runs.js";
import { InvalidRunActionError, parseMessage, parseStart } from "./actions.js";
import { parseItems, parseMessages, parseSegments, parseSessionTime, parseSnags } from "./records.js";

describe("run records", () => {
  it("reads a stopped item and a ticked one", () => {
    const items = parseItems("- [x] **1. Done.** <!-- id: aaa1 -->\n- [-] **2. Stopped.** <!-- id: bbb2 -->\n");
    expect(items.map((item) => [item.id, item.state])).toEqual([
      ["aaa1", ITEM_STATES.ticked],
      ["bbb2", ITEM_STATES.stopped],
    ]);
  });

  it("counts a segment as what it spent after it started", () => {
    const { tokens, models } = parseSegments(
      "sess\tclaude\thaiku\tpayload\t0\tinput=5,cache_write=1,cache_read=2,output=3,reasoning=4\tinput=8,cache_write=1,cache_read=2,output=3,reasoning=4\n",
    );
    expect(tokens).toEqual({ input: 3, cacheWrite: 0, cacheRead: 0, output: 0, reasoning: 0 });
    expect(models).toEqual([{ host: "claude", model: "haiku" }]);
  });

  it("sums working time and a pause from session lines", () => {
    const time = parseSessionTime(
      ["<!-- session-data\nid 1 2 10 1 1 ticked paused=0 host=claude/haiku\n-->", "<!-- session-data\nid 3 4 5 1 1 ticked paused=7 host=cursor/composer\n-->"],
      "nightly",
      "nightly",
    );
    expect(time).toEqual({ workingSeconds: 15, pausedSeconds: 7 });
  });

  it("gives a helper the sessions that name it, while its shift counts all of them", () => {
    const receipts = ["<!-- session-data\nid 1 2 600 1 1 ticked paused=0 run=nightly\nid 3 4 900 1 1 switched-away paused=0 run=nightly-helper-ab12\nid 5 6 60 1 1 ticked paused=0\n-->"];
    expect(parseSessionTime(receipts, "nightly", "nightly").workingSeconds).toBe(1560);
    expect(parseSessionTime(receipts, "nightly-helper-ab12", "nightly").workingSeconds).toBe(900);
    expect(parseSessionTime(receipts, "nightly-helper-cd34", "nightly").workingSeconds).toBe(0);
  });

  it("keeps a snag bullet and a filed pointer apart", () => {
    const log = parseSnags("# Snag log\n\n---\n\n- The count was off · a sample · fixed · 2026-11-18\n\nFiled: open snags; ../inbox/snag-log.md\n", "snag-log.md");
    expect(log?.entries).toEqual([{ text: "The count was off · a sample · fixed · 2026-11-18" }]);
    expect(log?.filed).toEqual({ label: "open snags", path: "../inbox/snag-log.md" });
  });

  it("reads a thread of messages, keeping a message's own lines and headings", () => {
    const thread = parseMessages(
      "# Messages\n\n## Owner · 2026-12-06 07:00:00 (UTC+04:00)\n\nFirst line.\n\n### Not a sender\nSecond line.\n\n## Worker · 2026-12-06 07:05:00 (UTC+04:00)\n\nDone.\n",
      "runs/x/inbox/messages.md",
    );
    expect(thread?.messages).toEqual([
      { from: MESSAGE_SENDERS.owner, time: "2026-12-06 07:00:00 (UTC+04:00)", text: "First line.\n\n### Not a sender\nSecond line." },
      { from: MESSAGE_SENDERS.worker, time: "2026-12-06 07:05:00 (UTC+04:00)", text: "Done." },
    ]);
    expect(parseMessages(null, null)).toBeNull();
  });

  it("refuses a start that names no plan and a message with no text", () => {
    expect(() => parseStart({ host: "claude" })).toThrow(InvalidRunActionError);
    expect(() => parseMessage({ text: "  " })).toThrow(InvalidRunActionError);
    expect(parseStart({ plan: "label-the-folders", host: "claude", background: true }).background).toBe(true);
  });
});
