import type { ShiftDetail } from "@contracts/shifts";
import { ITEM_STATES, RECEIPT_KINDS } from "@contracts/shifts";
import type { TimelineEvent } from "@contracts/timeline";
import { TIMELINE_KINDS } from "@contracts/timeline";
import { act, screen } from "@testing-library/react";
import { type ReactNode, useState } from "react";
import { renderToString } from "react-dom/server";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { MantineProvider } from "@mantine/core";
import * as parser from "@shared/markdown/parse";
import { ReceiptView } from "@shared/records/ReceiptView";
import { ShiftLogView } from "@shared/records/ShiftLogView";
import { stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { emptyShift } from "../../../test/shift";
import type { ShiftDecisions } from "./shift-decisions";
import { ShiftMoments } from "./ShiftMoments";
import { ShiftFindings } from "./shift-findings";

vi.mock("@shared/markdown/parse", { spy: true });

const COUNT = 150;
const EVENTS = Array.from({ length: COUNT }, (_, index): TimelineEvent => ({
  id: `e${String(index)}`, kind: TIMELINE_KINDS.itemStarted, at: new Date(Date.UTC(2026, 11, 20, 1, index)).toISOString(), itemId: "a1aa", decisionId: null, title: `Moment ${String(index)}`, role: null, number: null, failed: false, left: null, said: null,
}));
const LINES = Array.from({ length: COUNT }, (_, index) => `- 2026-12-20 01:00 (UTC+04:00) · step ${String(index)}`);
const SNAGS = { path: ".nightshift/shifts/s/inbox/snag-log.md", entries: Array.from({ length: COUNT }, (_, index) => ({ id: `s${String(index)}`, itemId: null, text: `Snag ${String(index)}`, title: `Snag ${String(index)}`, evidence: "", disposition: null, day: "", path: `.nightshift/shifts/s/inbox/snags/snag-${String(index)}.md` })), filed: null };
const SHIFT = emptyShift("s", { items: [{ number: 1, id: "a1aa", title: "Write it", state: ITEM_STATES.ticked, closing: null, ownerMarked: false, receiptId: "r1", criteria: [], builder: null }], snags: SNAGS });
const NONE: ShiftDecisions = { decisions: [], missing: [], moved: new Map(), isPending: false, error: null, hasData: true, refetch: () => undefined };

/** Draws a part of the shift's page, and gives what draws it again after `count` more of the shift's writes. */
const live = (part: (shift: ShiftDetail, count: number) => ReactNode): ((count: number) => void) => {
  let write: (count: number) => void = () => undefined;
  const Page = () => {
    const [count, setCount] = useState(0);
    write = setCount;
    // Each write gives a new answer, and what did not change in it is the same as before.
    return part({ ...SHIFT, open: count }, count);
  };
  renderWithProviders(<Page />);
  return (count) => { act(() => { write(count); }); };
};

const wordsRead = () => vi.mocked(parser.parseInline).mock.calls.map(([words]) => words);

describe("the records of a long shift that still runs", () => {
  beforeEach(() => { stubFetch(() => new Response("{}", { status: 404 })); });

  it("draws only the moment that came, and none of those before it", () => {
    const write = live((shift, count) => <ShiftMoments projectId="p" shift={shift} events={EVENTS.slice(0, COUNT - 1 + count)} decisions={NONE} empty="" onOpenDecision={() => undefined} />);
    vi.clearAllMocks();
    write(1);
    expect(new Set(wordsRead())).toEqual(new Set([`Moment ${String(COUNT - 1)}`]));
    expect(screen.getAllByRole("listitem")).toHaveLength(COUNT);
  });

  it("opens with its first moments, before the ones no screen holds are drawn", () => {
    const first = renderToString(<MantineProvider><ShiftMoments projectId="p" shift={SHIFT} events={EVENTS} decisions={NONE} empty="" onOpenDecision={() => undefined} /></MantineProvider>);
    expect(first).toContain("Moment 0<");
    expect(first).not.toContain(`Moment ${String(COUNT - 1)}`);
  });

  it.each([
    ["the log", (): ReactNode => <ShiftLogView lines={LINES} />],
    ["the findings", (shift: ShiftDetail): ReactNode => <ShiftFindings projectId="p1" shift={shift} />],
  ])("leaves %s as it stands while nothing is added to it", (_, part) => {
    const write = live(part);
    vi.clearAllMocks();
    write(1);
    expect([...vi.mocked(parser.lineRest).mock.calls, ...vi.mocked(parser.parseBlocks).mock.calls]).toEqual([]);
  });

  it("leaves an open receipt as it stands while the shift goes on around it", () => {
    const markdown = `# 1. Write it\n\n## What was delivered\n\n${LINES.map((_, index) => `- part ${String(index)}, see [it](part-${String(index)}.md)`).join("\n")}`;
    const receipt = { id: "r1", itemId: "a1aa", path: ".nightshift/shifts/s/receipts/r1.md", kind: RECEIPT_KINDS.receipt, markdown };
    const drawn = vi.spyOn(JSON, "stringify");
    const write = live((shift) => <ReceiptView projectId="p1" shiftId="s" receipt={receipt} shift={shift} />);
    drawn.mockClear();
    write(1);
    expect(drawn.mock.results.filter(({ value }) => String(value).includes("part-"))).toEqual([]);
    drawn.mockRestore();
  });
});
